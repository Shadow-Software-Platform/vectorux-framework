"use strict";

/**
 * Zero-dependency VS Code extension for VectorUX DSL (.vux / .vuxdsl).
 * Bridges VS Code language providers directly to `vux dsl lsp` over JSON-RPC 2.0 stdio
 * with Content-Length framing — requires ZERO `npm install` or external bundles.
 */
const { spawn, execFile } = require("node:child_process");

class VuxLspStdioClient {
  constructor(serverPath, diagnosticsCollection, vscode) {
    this.serverPath = serverPath;
    this.diagnostics = diagnosticsCollection;
    this.vscode = vscode;
    this.proc = null;
    this.nextId = 1;
    this.pending = new Map();
    this.rxBuf = Buffer.alloc(0);
    this.initialized = false;
  }

  start() {
    if (this.proc) return;
    this.proc = spawn(this.serverPath, ["dsl", "lsp"], { stdio: ["pipe", "pipe", "pipe"] });
    this.proc.stdout.on("data", (chunk) => this._onData(chunk));
    this.proc.on("exit", () => {
      this.proc = null;
      this.initialized = false;
      for (const [, entry] of this.pending) {
        entry.reject(new Error("vux dsl lsp exited"));
      }
      this.pending.clear();
    });
    this.request("initialize", {
      processId: process.pid,
      rootUri: null,
      capabilities: {},
    })
      .then(() => {
        this.notify("initialized", {});
        this.initialized = true;
      })
      .catch(() => {});
  }

  stop() {
    if (!this.proc) return;
    try {
      this.notify("exit", {});
      this.proc.kill();
    } catch (_) {}
    this.proc = null;
  }

  _writeFrame(obj) {
    if (!this.proc || !this.proc.stdin.writable) return;
    const body = Buffer.from(JSON.stringify(obj), "utf8");
    const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii");
    this.proc.stdin.write(Buffer.concat([header, body]));
  }

  notify(method, params) {
    this._writeFrame({ jsonrpc: "2.0", method, params });
  }

  request(method, params) {
    return new Promise((resolve, reject) => {
      if (!this.proc) {
        reject(new Error("LSP server not running"));
        return;
      }
      const id = this.nextId++;
      this.pending.set(id, { resolve, reject });
      this._writeFrame({ jsonrpc: "2.0", id, method, params });
    });
  }

  _onData(chunk) {
    this.rxBuf = Buffer.concat([this.rxBuf, chunk]);
    while (true) {
      const sep = this.rxBuf.indexOf("\r\n\r\n");
      if (sep < 0) return;
      const headerStr = this.rxBuf.slice(0, sep).toString("ascii");
      const m = /Content-Length:\s*(\d+)/i.exec(headerStr);
      if (!m) {
        this.rxBuf = this.rxBuf.slice(sep + 4);
        continue;
      }
      const len = Number.parseInt(m[1], 10);
      const total = sep + 4 + len;
      if (this.rxBuf.length < total) return;
      const bodyStr = this.rxBuf.slice(sep + 4, total).toString("utf8");
      this.rxBuf = this.rxBuf.slice(total);
      let msg;
      try {
        msg = JSON.parse(bodyStr);
      } catch (_) {
        continue;
      }
      if (msg.id !== undefined && this.pending.has(msg.id)) {
        const entry = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) entry.reject(new Error(msg.error.message || "LSP error"));
        else entry.resolve(msg.result);
      } else if (msg.method === "textDocument/publishDiagnostics" && msg.params) {
        this._publishDiagnostics(msg.params);
      }
    }
  }

  _publishDiagnostics(params) {
    const uri = this.vscode.Uri.parse(params.uri);
    const diags = (params.diagnostics || []).map((d) => {
      const range = new this.vscode.Range(
        d.range.start.line,
        d.range.start.character,
        d.range.end.line,
        d.range.end.character
      );
      const sevMap = {
        1: this.vscode.DiagnosticSeverity.Error,
        2: this.vscode.DiagnosticSeverity.Warning,
        3: this.vscode.DiagnosticSeverity.Information,
        4: this.vscode.DiagnosticSeverity.Hint,
      };
      const diag = new this.vscode.Diagnostic(
        range,
        d.message,
        sevMap[d.severity] ?? this.vscode.DiagnosticSeverity.Information
      );
      diag.code = d.code;
      diag.source = d.source || "vectorux-dsl";
      return diag;
    });
    this.diagnostics.set(uri, diags);
  }
}

function activate(context) {
  const vscode = require("vscode");
  const cfg = vscode.workspace.getConfiguration("vuxdsl");
  const serverPath = cfg.get("serverPath") || "vux";
  const diags = vscode.languages.createDiagnosticCollection("vuxdsl");
  const client = new VuxLspStdioClient(serverPath, diags, vscode);
  client.start();

  const selector = { language: "vuxdsl", scheme: "file" };

  const syncDoc = (doc) => {
    if (doc.languageId !== "vuxdsl") return;
    client.notify("textDocument/didOpen", {
      textDocument: {
        uri: doc.uri.toString(),
        languageId: "vuxdsl",
        version: doc.version,
        text: doc.getText(),
      },
    });
  };

  vscode.workspace.textDocuments.forEach(syncDoc);
  context.subscriptions.push(
    diags,
    vscode.workspace.onDidOpenTextDocument(syncDoc),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.document.languageId !== "vuxdsl") return;
      client.notify("textDocument/didChange", {
        textDocument: { uri: e.document.uri.toString(), version: e.document.version },
        contentChanges: [{ text: e.document.getText() }],
      });
    }),
    vscode.languages.registerCompletionItemProvider(
      selector,
      {
        async provideCompletionItems(doc, pos) {
          const res = await client
            .request("textDocument/completion", {
              textDocument: { uri: doc.uri.toString() },
              position: { line: pos.line, character: pos.character },
            })
            .catch(() => null);
          const items = (res && res.items) || [];
          return items.map((it) => {
            const ci = new vscode.CompletionItem(it.label, it.kind || vscode.CompletionItemKind.Keyword);
            ci.detail = it.detail;
            ci.documentation = it.documentation;
            if (it.insertTextFormat === 2 && it.insertText) {
              ci.insertText = new vscode.SnippetString(it.insertText);
            } else if (it.insertText) {
              ci.insertText = it.insertText;
            }
            return ci;
          });
        },
      },
      ".",
      ":",
      "$",
      "#",
      " "
    ),
    vscode.languages.registerHoverProvider(selector, {
      async provideHover(doc, pos) {
        const res = await client
          .request("textDocument/hover", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: pos.line, character: pos.character },
          })
          .catch(() => null);
        if (!res || !res.contents) return null;
        return new vscode.Hover(res.contents.value || String(res.contents));
      },
    }),
    vscode.languages.registerDefinitionProvider(selector, {
      async provideDefinition(doc, pos) {
        const res = await client
          .request("textDocument/definition", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: pos.line, character: pos.character },
          })
          .catch(() => null);
        if (!res || !res.uri) return null;
        return new vscode.Location(
          vscode.Uri.parse(res.uri),
          new vscode.Range(
            res.range.start.line,
            res.range.start.character,
            res.range.end.line,
            res.range.end.character
          )
        );
      },
    }),
    vscode.languages.registerReferenceProvider(selector, {
      async provideReferences(doc, pos) {
        const res = await client
          .request("textDocument/references", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: pos.line, character: pos.character },
          })
          .catch(() => []);
        return (res || []).map(
          (loc) =>
            new vscode.Location(
              vscode.Uri.parse(loc.uri),
              new vscode.Range(
                loc.range.start.line,
                loc.range.start.character,
                loc.range.end.line,
                loc.range.end.character
              )
            )
        );
      },
    }),
    vscode.languages.registerDocumentFormattingEditProvider(selector, {
      async provideDocumentFormattingEdits(doc) {
        const res = await client
          .request("textDocument/formatting", {
            textDocument: { uri: doc.uri.toString() },
            options: { tabSize: 2, insertSpaces: true },
          })
          .catch(() => []);
        return (res || []).map(
          (ed) =>
            new vscode.TextEdit(
              new vscode.Range(
                ed.range.start.line,
                ed.range.start.character,
                ed.range.end.line,
                ed.range.end.character
              ),
              ed.newText
            )
        );
      },
    }),
    vscode.commands.registerCommand("vuxdsl.restartServer", () => {
      client.stop();
      client.start();
      vscode.window.showInformationMessage("VectorUX DSL Language Server restarted.");
    }),
    vscode.commands.registerCommand("vuxdsl.compilePreview", () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;
      execFile(serverPath, ["dsl", "compile", editor.document.fileName], (err, stdout, stderr) => {
        if (err) {
          vscode.window.showErrorMessage(`vux dsl compile failed: ${stderr || err.message}`);
          return;
        }
        const out = vscode.window.createOutputChannel("VectorUX DSL");
        out.clear();
        out.appendLine(stdout);
        out.show(true);
      });
    }),
    { dispose: () => client.stop() }
  );
}

function deactivate() {}

module.exports = { activate, deactivate, VuxLspStdioClient };
