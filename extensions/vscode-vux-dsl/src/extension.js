"use strict";

/**
 * Zero-dependency VS Code extension for VectorUX DSL (.vux / .vuxdsl).
 * Bridges VS Code language providers directly to `vux dsl lsp` over JSON-RPC 2.0 stdio
 * with Content-Length framing — requires ZERO `npm install` or external bundles.
 */
const { spawn, execFile } = require("node:child_process");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const crypto = require("node:crypto");

const MAX_RX_BUFFER_BYTES = 8 * 1024 * 1024;
const REQUEST_TIMEOUT_MS = 10_000;
const SEMANTIC_TOKEN_TYPES = [
  "keyword",
  "type",
  "property",
  "string",
  "number",
  "enumMember",
  "variable",
  "class",
  "comment",
  "operator",
  "event",
  "function",
];

class VuxLspStdioClient {
  constructor(serverPath, diagnosticsCollection, vscode, outputChannel = null) {
    this.serverPath = serverPath;
    this.diagnostics = diagnosticsCollection;
    this.vscode = vscode;
    this.outputChannel = outputChannel;
    this.proc = null;
    this.nextId = 1;
    this.pending = new Map();
    this.rxBuf = Buffer.alloc(0);
    this.initialized = false;
    this.readyPromise = Promise.reject(new Error("LSP server not started"));
    this.readyPromise.catch(() => {});
  }

  _log(msg) {
    if (this.outputChannel && typeof this.outputChannel.appendLine === "function") {
      this.outputChannel.appendLine(msg);
    }
  }

  _rejectAllPending(err) {
    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(err);
    }
    this.pending.clear();
  }

  start() {
    if (this.proc) return this.readyPromise;
    this.rxBuf = Buffer.alloc(0);
    this.initialized = false;

    let proc;
    try {
      proc = spawn(this.serverPath, ["dsl", "lsp"], { stdio: ["pipe", "pipe", "pipe"] });
    } catch (err) {
      this._log(`[vux-lsp] spawn failed: ${err.message}`);
      this.readyPromise = Promise.reject(err);
      this.readyPromise.catch(() => {});
      return this.readyPromise;
    }

    this.proc = proc;
    proc.stdin.on("error", (err) => {
      this._log(`[vux-lsp stdin error] ${err.message}`);
    });
    proc.stdout.on("data", (chunk) => {
      if (this.proc !== proc) return;
      this._onData(chunk);
    });
    proc.stderr.on("data", (chunk) => {
      if (this.proc !== proc) return;
      const txt = chunk.toString("utf8").trimEnd();
      if (txt) this._log(`[vux-lsp stderr] ${txt}`);
    });
    proc.on("error", (err) => {
      this._log(`[vux-lsp error] ${err.message}`);
      if (this.proc !== proc) return;
      this.proc = null;
      this.initialized = false;
      this._rejectAllPending(new Error(`vux dsl lsp error: ${err.message}`));
    });
    proc.on("exit", (code, signal) => {
      if (this.proc !== proc) return;
      this.proc = null;
      this.initialized = false;
      this._rejectAllPending(
        new Error(`vux dsl lsp exited (code=${code}, signal=${signal})`)
      );
    });

    this.readyPromise = this._rawRequest("initialize", {
      processId: process.pid,
      rootUri: null,
      capabilities: {},
    }).then((res) => {
      if (this.proc !== proc) return res;
      this._writeFrame({ jsonrpc: "2.0", method: "initialized", params: {} });
      this.initialized = true;
      return res;
    });
    this.readyPromise.catch((err) => {
      this._log(`[vux-lsp] initialize failed: ${err.message}`);
    });
    return this.readyPromise;
  }

  async stop() {
    const proc = this.proc;
    if (!proc) return;
    this.initialized = false;
    try {
      await Promise.race([
        this._rawRequest("shutdown", null).catch(() => {}),
        new Promise((r) => setTimeout(r, 500)),
      ]);
      if (this.proc === proc) {
        this._writeFrame({ jsonrpc: "2.0", method: "exit", params: {} });
      }
    } catch (_) {
      // Best-effort graceful LSP shutdown.
    }
    // Detach `this.proc` BEFORE killing/waiting so late exit/error events from this
    // dying process can never clobber a newly started replacement process.
    if (this.proc === proc) {
      this.proc = null;
      this._rejectAllPending(new Error("vux dsl lsp stopped"));
    }
    await new Promise((resolve) => {
      if (proc.exitCode !== null || proc.killed) {
        resolve();
        return;
      }
      const killTimer = setTimeout(() => {
        try {
          proc.kill();
        } catch (_) {}
        resolve();
      }, 500);
      proc.once("exit", () => {
        clearTimeout(killTimer);
        resolve();
      });
    });
  }

  _writeFrame(obj) {
    if (!this.proc || !this.proc.stdin || !this.proc.stdin.writable || this.proc.stdin.destroyed) {
      return false;
    }
    const body = Buffer.from(JSON.stringify(obj), "utf8");
    const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii");
    try {
      this.proc.stdin.write(Buffer.concat([header, body]));
      return true;
    } catch (err) {
      this._log(`[vux-lsp stdin write error] ${err.message}`);
      return false;
    }
  }

  _rawRequest(method, params) {
    return new Promise((resolve, reject) => {
      if (!this.proc) {
        reject(new Error("LSP server not running"));
        return;
      }
      const id = this.nextId++;
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) {
          reject(new Error(`LSP request '${method}' timed out after ${REQUEST_TIMEOUT_MS}ms`));
        }
      }, REQUEST_TIMEOUT_MS);
      this.pending.set(id, { resolve, reject, timer });
      if (!this._writeFrame({ jsonrpc: "2.0", id, method, params })) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(new Error("LSP stdin not writable"));
      }
    });
  }

  notify(method, params) {
    if (method === "initialized" || method === "exit") {
      this._writeFrame({ jsonrpc: "2.0", method, params });
      return Promise.resolve();
    }
    return this.readyPromise
      .then(() => {
        this._writeFrame({ jsonrpc: "2.0", method, params });
      })
      .catch(() => {});
  }

  async request(method, params) {
    if (method === "initialize" || method === "shutdown") {
      return this._rawRequest(method, params);
    }
    await this.readyPromise;
    return this._rawRequest(method, params);
  }

  _onData(chunk) {
    if (this.rxBuf.length + chunk.length > MAX_RX_BUFFER_BYTES) {
      this._log(`[vux-lsp] rx buffer exceeded ${MAX_RX_BUFFER_BYTES} bytes; resetting stream`);
      this.rxBuf = Buffer.alloc(0);
      this._rejectAllPending(new Error("LSP rx buffer overflow"));
      return;
    }
    this.rxBuf = Buffer.concat([this.rxBuf, chunk]);
    while (true) {
      const sep = this.rxBuf.indexOf("\r\n\r\n");
      if (sep < 0) return;
      const headerStr = this.rxBuf.subarray(0, sep).toString("ascii");
      const m = /^Content-Length:\s*(\d+)\r?$/im.exec(headerStr);
      if (!m) {
        this.rxBuf = this.rxBuf.subarray(sep + 4);
        continue;
      }
      const len = Number.parseInt(m[1], 10);
      if (!Number.isSafeInteger(len) || len < 0 || len > MAX_RX_BUFFER_BYTES) {
        this._log(`[vux-lsp] invalid Content-Length ${m[1]}; dropping buffer`);
        this.rxBuf = Buffer.alloc(0);
        return;
      }
      const total = sep + 4 + len;
      if (this.rxBuf.length < total) return;
      const bodyStr = this.rxBuf.subarray(sep + 4, total).toString("utf8");
      this.rxBuf = this.rxBuf.subarray(total);
      let msg;
      try {
        msg = JSON.parse(bodyStr);
      } catch (_) {
        continue;
      }
      if (msg.id !== undefined && this.pending.has(msg.id)) {
        const entry = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        clearTimeout(entry.timer);
        if (msg.error) entry.reject(new Error(msg.error.message || "LSP error"));
        else entry.resolve(msg.result);
      } else if (msg.method === "textDocument/publishDiagnostics" && msg.params) {
        this._publishDiagnostics(msg.params);
      }
    }
  }

  _publishDiagnostics(params) {
    if (!this.diagnostics || !this.vscode) return;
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

function lspRangeToVscodeRange(vscode, r) {
  return new vscode.Range(
    r.start.line,
    r.start.character,
    r.end.line,
    r.end.character
  );
}

function mapDocSymbols(vscode, syms) {
  return (syms || []).map((s) => {
    const kind = Math.max(0, (s.kind || 13) - 1);
    const ds = new vscode.DocumentSymbol(
      s.name || "",
      s.detail || "",
      kind,
      lspRangeToVscodeRange(vscode, s.range),
      lspRangeToVscodeRange(vscode, s.selectionRange || s.range)
    );
    if (Array.isArray(s.children) && s.children.length > 0) {
      ds.children = mapDocSymbols(vscode, s.children);
    }
    return ds;
  });
}

let activeClient = null;

function activate(context) {
  const vscode = require("vscode");
  const getServerPath = () => vscode.workspace.getConfiguration("vuxdsl").get("serverPath") || "vux";
  const outputChannel = vscode.window.createOutputChannel("VectorUX DSL");
  const diags = vscode.languages.createDiagnosticCollection("vuxdsl");
  const client = new VuxLspStdioClient(getServerPath(), diags, vscode, outputChannel);
  activeClient = client;
  client.start();

  const selector = [
    { language: "vuxdsl", scheme: "file" },
    { language: "vuxdsl", scheme: "untitled" },
  ];

  const syncDoc = (doc) => {
    if (!doc || doc.languageId !== "vuxdsl") return;
    client.notify("textDocument/didOpen", {
      textDocument: {
        uri: doc.uri.toString(),
        languageId: "vuxdsl",
        version: doc.version,
        text: doc.getText(),
      },
    });
  };

  const syncAllOpenDocs = () => {
    vscode.workspace.textDocuments.forEach(syncDoc);
  };

  syncAllOpenDocs();

  const semanticLegend = new vscode.SemanticTokensLegend(SEMANTIC_TOKEN_TYPES, []);

  context.subscriptions.push(
    outputChannel,
    diags,
    vscode.workspace.onDidOpenTextDocument(syncDoc),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.document.languageId !== "vuxdsl") return;
      client.notify("textDocument/didChange", {
        textDocument: { uri: e.document.uri.toString(), version: e.document.version },
        contentChanges: [{ text: e.document.getText() }],
      });
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (!doc || doc.languageId !== "vuxdsl") return;
      client.notify("textDocument/didClose", {
        textDocument: { uri: doc.uri.toString() },
      });
      diags.delete(doc.uri);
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
            // LSP CompletionItemKind is 1-based; VS Code CompletionItemKind enum is 0-based.
            const vsKind = Math.max(0, (it.kind || 14) - 1);
            const ci = new vscode.CompletionItem(it.label, vsKind);
            ci.detail = it.detail;
            if (it.documentation) {
              const docText =
                typeof it.documentation === "string"
                  ? it.documentation
                  : it.documentation.value || "";
              ci.documentation = new vscode.MarkdownString(docText);
            }
            if (it.sortText) {
              ci.sortText = it.sortText;
            }
            const rawText = (it.textEdit && it.textEdit.newText) || it.insertText;
            if (it.textEdit && it.textEdit.range) {
              ci.range = lspRangeToVscodeRange(vscode, it.textEdit.range);
            }
            if (it.insertTextFormat === 2 && rawText) {
              ci.insertText = new vscode.SnippetString(rawText);
            } else if (rawText) {
              ci.insertText = rawText;
            }
            return ci;
          });
        },
      },
      ".",
      ":",
      "$",
      "(",
      " ",
      "#",
      "@"
    ),
    vscode.languages.registerSignatureHelpProvider(
      selector,
      {
        async provideSignatureHelp(doc, pos) {
          const res = await client
            .request("textDocument/signatureHelp", {
              textDocument: { uri: doc.uri.toString() },
              position: { line: pos.line, character: pos.character },
            })
            .catch(() => null);
          if (!res || !Array.isArray(res.signatures) || res.signatures.length === 0) {
            return null;
          }
          const help = new vscode.SignatureHelp();
          help.activeSignature = res.activeSignature || 0;
          help.activeParameter = res.activeParameter || 0;
          help.signatures = res.signatures.map((sig) => {
            const docStr =
              typeof sig.documentation === "string"
                ? new vscode.MarkdownString(sig.documentation)
                : sig.documentation && sig.documentation.value
                ? new vscode.MarkdownString(sig.documentation.value)
                : undefined;
            const info = new vscode.SignatureInformation(sig.label || "", docStr);
            info.parameters = (sig.parameters || []).map(
              (p) =>
                new vscode.ParameterInformation(
                  p.label || "",
                  typeof p.documentation === "string"
                    ? new vscode.MarkdownString(p.documentation)
                    : undefined
                )
            );
            return info;
          });
          return help;
        },
      },
      "(",
      ","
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
        const val =
          typeof res.contents === "string"
            ? res.contents
            : res.contents.value || String(res.contents);
        return new vscode.Hover(new vscode.MarkdownString(val));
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
          lspRangeToVscodeRange(vscode, res.range)
        );
      },
    }),
    vscode.languages.registerReferenceProvider(selector, {
      async provideReferences(doc, pos, refCtx) {
        const res = await client
          .request("textDocument/references", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: pos.line, character: pos.character },
            context: {
              includeDeclaration: !!(refCtx && refCtx.includeDeclaration),
            },
          })
          .catch(() => []);
        return (res || []).map(
          (loc) =>
            new vscode.Location(
              vscode.Uri.parse(loc.uri),
              lspRangeToVscodeRange(vscode, loc.range)
            )
        );
      },
    }),
    vscode.languages.registerDocumentSymbolProvider(selector, {
      async provideDocumentSymbols(doc) {
        const res = await client
          .request("textDocument/documentSymbol", {
            textDocument: { uri: doc.uri.toString() },
          })
          .catch(() => []);
        return mapDocSymbols(vscode, res);
      },
    }),
    vscode.languages.registerDocumentSemanticTokensProvider(
      selector,
      {
        async provideDocumentSemanticTokens(doc) {
          const res = await client
            .request("textDocument/semanticTokens/full", {
              textDocument: { uri: doc.uri.toString() },
            })
            .catch(() => null);
          const data = (res && Array.isArray(res.data) && res.data) || [];
          return new vscode.SemanticTokens(new Uint32Array(data));
        },
      },
      semanticLegend
    ),
    vscode.languages.registerCodeActionsProvider(
      selector,
      {
        async provideCodeActions(doc, range) {
          const res = await client
            .request("textDocument/codeAction", {
              textDocument: { uri: doc.uri.toString() },
              range: {
                start: { line: range.start.line, character: range.start.character },
                end: { line: range.end.line, character: range.end.character },
              },
              context: { diagnostics: [] },
            })
            .catch(() => []);
          return (res || []).map((act) => {
            const ca = new vscode.CodeAction(
              act.title || "Apply VectorUX QuickFix",
              vscode.CodeActionKind.QuickFix
            );
            ca.isPreferred = !!act.isPreferred;
            if (act.edit && act.edit.changes) {
              const we = new vscode.WorkspaceEdit();
              for (const [uriStr, edits] of Object.entries(act.edit.changes)) {
                const targetUri = vscode.Uri.parse(uriStr);
                for (const ed of edits || []) {
                  we.replace(
                    targetUri,
                    lspRangeToVscodeRange(vscode, ed.range),
                    ed.newText ?? ""
                  );
                }
              }
              ca.edit = we;
            }
            return ca;
          });
        },
      },
      { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }
    ),
    vscode.languages.registerDocumentFormattingEditProvider(selector, {
      async provideDocumentFormattingEdits(doc, options) {
        const res = await client
          .request("textDocument/formatting", {
            textDocument: { uri: doc.uri.toString() },
            options: {
              tabSize: (options && options.tabSize) || 2,
              insertSpaces: options && options.insertSpaces !== undefined ? options.insertSpaces : true,
            },
          })
          .catch(() => []);
        return (res || []).map(
          (ed) =>
            new vscode.TextEdit(
              lspRangeToVscodeRange(vscode, ed.range),
              ed.newText
            )
        );
      },
    }),
    vscode.commands.registerCommand("vuxdsl.restartServer", async () => {
      await client.stop();
      client.serverPath = getServerPath();
      client.start();
      syncAllOpenDocs();
      vscode.window.showInformationMessage("VectorUX DSL Language Server restarted.");
    }),
    vscode.commands.registerCommand("vuxdsl.compilePreview", () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;
      const doc = editor.document;
      let targetPath = doc.fileName;
      let tempPath = null;
      if (doc.isDirty || doc.isUntitled || !targetPath) {
        const suffix = crypto.randomBytes(6).toString("hex");
        tempPath = path.join(os.tmpdir(), `vuxdsl_preview_${process.pid}_${suffix}.vux`);
        try {
          fs.writeFileSync(tempPath, doc.getText(), "utf8");
          targetPath = tempPath;
        } catch (writeErr) {
          vscode.window.showErrorMessage(`Failed to stage unsaved buffer: ${writeErr.message}`);
          return;
        }
      }
      execFile(getServerPath(), ["dsl", "compile", targetPath], (err, stdout, stderr) => {
        if (tempPath) {
          fs.unlink(tempPath, () => {});
        }
        outputChannel.clear();
        if (stdout) outputChannel.appendLine(stdout);
        if (stderr) outputChannel.appendLine(stderr);
        outputChannel.show(true);
        if (err) {
          vscode.window.showErrorMessage(
            `vux dsl compile failed: ${(stderr || stdout || err.message).trim().split("\n")[0]}`
          );
        }
      });
    }),
    vscode.commands.registerCommand("vuxdsl.syncToStudio", async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;
      const doc = editor.document;
      const cfg = vscode.workspace.getConfiguration("vuxdsl");
      const baseUrl = String(cfg.get("platformUrl", "http://127.0.0.1:8787") || "http://127.0.0.1:8787");
      const relName = sanitizeRelFilename(path.basename(doc.fileName || "active.vuxdsl"));
      try {
        const res = await syncDocumentToPlatform(baseUrl, relName, doc.getText());
        outputChannel.appendLine(`[vux-platform] synced ${relName} -> ${res}`);
        vscode.window.showInformationMessage(`VectorUX Studio synced ${relName}.`);
      } catch (err) {
        vscode.window.showErrorMessage(`VUX-Studio sync failed: ${err.message}`);
      }
    }),
    {
      dispose: () => {
        if (activeClient === client) activeClient = null;
        client.stop();
      },
    }
  );
}

function sanitizeRelFilename(name) {
  const clean = String(name || "active.vuxdsl").replace(/[^A-Za-z0-9._-]/g, "_");
  return clean.replace(/^\.+/, "") || "active.vuxdsl";
}

function syncDocumentToPlatform(platformBaseUrl, relPath, textContent) {
  return new Promise((resolve, reject) => {
    let u;
    try {
      u = new URL(platformBaseUrl);
    } catch (e) {
      reject(new Error(`invalid platformUrl '${platformBaseUrl}'`));
      return;
    }
    const host = u.hostname;
    if (host !== "127.0.0.1" && host !== "localhost" && host !== "::1") {
      reject(new Error(`refusing non-loopback platformUrl host '${host}'`));
      return;
    }
    const safeRel = sanitizeRelFilename(relPath);
    const payload = Buffer.from(String(textContent || ""), "utf8");
    const req = http.request(
      {
        hostname: host,
        port: Number(u.port || 8787),
        path: `/api/files/${encodeURIComponent(safeRel)}`,
        method: "PUT",
        headers: {
          Host: `${host}:${Number(u.port || 8787)}`,
          Origin: `${u.protocol}//${host}:${Number(u.port || 8787)}`,
          "Content-Type": "text/plain; charset=utf-8",
          "Content-Length": payload.length,
        },
        timeout: 3000,
      },
      (res) => {
        const chunks = [];
        res.on("data", (c) => chunks.push(c));
        res.on("end", () => {
          const body = Buffer.concat(chunks).toString("utf8");
          if (res.statusCode >= 200 && res.statusCode < 300) {
            resolve(body);
          } else {
            reject(new Error(`HTTP ${res.statusCode}: ${body}`));
          }
        });
      }
    );
    req.on("error", reject);
    req.on("timeout", () => req.destroy(new Error("platform sync timed out")));
    req.write(payload);
    req.end();
  });
}

function deactivate() {
  if (activeClient) {
    const client = activeClient;
    activeClient = null;
    return client.stop();
  }
  return undefined;
}

module.exports = {
  activate,
  deactivate,
  VuxLspStdioClient,
  SEMANTIC_TOKEN_TYPES,
  sanitizeRelFilename,
  syncDocumentToPlatform,
};
