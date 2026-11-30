//! Exhaustive frozen WHATWG HTML Living Standard (2026-11-27), `<input>` type state,
//! SVG 2.0 Core, MathML Core, and 2025/2026 interactive HTML API enumerations
//! (`VUX-SPEC-03` §3.4.1, exact bijection with `docs/specs/whatwg_html_elements.json`).

use alloc::collections::BTreeMap;
use alloc::string::String;

/// Exact count of WHATWG 2026-11-27 HTML elements (115 concrete + `AutonomousCustomElement`).
pub const HTML_TAG_COUNT: usize = 116;

/// Exact count of WHATWG `<input type="...">` control states.
pub const INPUT_TYPE_COUNT: usize = 22;

/// Exact count of SVG 2.0 Core analytical subset elements.
pub const SVG_CORE_TAG_COUNT: usize = 26;

/// Exact count of MathML Core analytical subset elements.
pub const MATH_CORE_TAG_COUNT: usize = 28;

/// Exhaustive 116-variant WHATWG 2026-11-27 HTML element enum
/// (exact 1-to-1 bijection with `docs/specs/whatwg_html_elements.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HtmlTag {
    // w1_document_meta.rs (12)
    Html,
    Head,
    Title,
    Base,
    Link,
    Meta,
    Style,
    Script,
    Noscript,
    Template,
    Slot,
    AutonomousCustomElement,

    // w2_sections_text.rs (62)
    Body,
    Article,
    Section,
    Nav,
    Aside,
    Header,
    Footer,
    Main,
    Address,
    Hgroup,
    Search,
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
    Div,
    P,
    Hr,
    Pre,
    Blockquote,
    Ol,
    Ul,
    Menu,
    Li,
    Dl,
    Dt,
    Dd,
    Figure,
    Figcaption,
    A,
    Em,
    Strong,
    Small,
    S,
    Cite,
    Q,
    Dfn,
    Abbr,
    Data,
    Time,
    Code,
    Var,
    Samp,
    Kbd,
    Sub,
    Sup,
    I,
    B,
    U,
    Mark,
    Span,
    Bdi,
    Bdo,
    Br,
    Wbr,
    Ruby,
    Rt,
    Rp,
    Ins,
    Del,

    // w3_tables_media_embed.rs (22)
    Table,
    Caption,
    Colgroup,
    Col,
    Tbody,
    Thead,
    Tfoot,
    Tr,
    Td,
    Th,
    Picture,
    Source,
    Img,
    Iframe,
    Embed,
    Object,
    Video,
    Audio,
    Track,
    Map,
    Area,
    Canvas,

    // w4_forms_inputs.rs (15)
    Form,
    Label,
    Input,
    Button,
    Select,
    SelectedContent,
    Datalist,
    Optgroup,
    Option,
    Textarea,
    Output,
    Progress,
    Meter,
    Fieldset,
    Legend,

    // w5_interactive_foreign.rs (5)
    Details,
    Summary,
    Dialog,
    Svg,
    Math,
}

impl HtmlTag {
    /// Complete ordered table of all 116 `HtmlTag` variants.
    pub const ALL: [HtmlTag; HTML_TAG_COUNT] = [
        // w1 (12)
        Self::Html,
        Self::Head,
        Self::Title,
        Self::Base,
        Self::Link,
        Self::Meta,
        Self::Style,
        Self::Script,
        Self::Noscript,
        Self::Template,
        Self::Slot,
        Self::AutonomousCustomElement,
        // w2 (62)
        Self::Body,
        Self::Article,
        Self::Section,
        Self::Nav,
        Self::Aside,
        Self::Header,
        Self::Footer,
        Self::Main,
        Self::Address,
        Self::Hgroup,
        Self::Search,
        Self::H1,
        Self::H2,
        Self::H3,
        Self::H4,
        Self::H5,
        Self::H6,
        Self::Div,
        Self::P,
        Self::Hr,
        Self::Pre,
        Self::Blockquote,
        Self::Ol,
        Self::Ul,
        Self::Menu,
        Self::Li,
        Self::Dl,
        Self::Dt,
        Self::Dd,
        Self::Figure,
        Self::Figcaption,
        Self::A,
        Self::Em,
        Self::Strong,
        Self::Small,
        Self::S,
        Self::Cite,
        Self::Q,
        Self::Dfn,
        Self::Abbr,
        Self::Data,
        Self::Time,
        Self::Code,
        Self::Var,
        Self::Samp,
        Self::Kbd,
        Self::Sub,
        Self::Sup,
        Self::I,
        Self::B,
        Self::U,
        Self::Mark,
        Self::Span,
        Self::Bdi,
        Self::Bdo,
        Self::Br,
        Self::Wbr,
        Self::Ruby,
        Self::Rt,
        Self::Rp,
        Self::Ins,
        Self::Del,
        // w3 (22)
        Self::Table,
        Self::Caption,
        Self::Colgroup,
        Self::Col,
        Self::Tbody,
        Self::Thead,
        Self::Tfoot,
        Self::Tr,
        Self::Td,
        Self::Th,
        Self::Picture,
        Self::Source,
        Self::Img,
        Self::Iframe,
        Self::Embed,
        Self::Object,
        Self::Video,
        Self::Audio,
        Self::Track,
        Self::Map,
        Self::Area,
        Self::Canvas,
        // w4 (15)
        Self::Form,
        Self::Label,
        Self::Input,
        Self::Button,
        Self::Select,
        Self::SelectedContent,
        Self::Datalist,
        Self::Optgroup,
        Self::Option,
        Self::Textarea,
        Self::Output,
        Self::Progress,
        Self::Meter,
        Self::Fieldset,
        Self::Legend,
        // w5 (5)
        Self::Details,
        Self::Summary,
        Self::Dialog,
        Self::Svg,
        Self::Math,
    ];

    /// Parses a lowercase HTML tag name into its exact `HtmlTag` variant.
    ///
    /// Recognizes all 115 concrete WHATWG tags and maps any hyphenated custom element name
    /// (including `"autonomous-custom-element"`) to `HtmlTag::AutonomousCustomElement`.
    /// Unknown non-hyphenated tag names fall back to `HtmlTag::Span` (generic inline container).
    pub fn from_str_lowercase(tag: &str) -> Self {
        match Self::try_from_str_lowercase(tag) {
            Some(t) => t,
            None => Self::Span,
        }
    }

    /// Strict parser returning `Some(HtmlTag)` for all 115 concrete tags and valid hyphenated
    /// autonomous custom element names, and `None` for unknown non-hyphenated tags.
    pub fn try_from_str_lowercase(tag: &str) -> Option<Self> {
        let matched = match tag {
            // w1 (12)
            "html" => Self::Html,
            "head" => Self::Head,
            "title" => Self::Title,
            "base" => Self::Base,
            "link" => Self::Link,
            "meta" => Self::Meta,
            "style" => Self::Style,
            "script" => Self::Script,
            "noscript" => Self::Noscript,
            "template" => Self::Template,
            "slot" => Self::Slot,
            "autonomous-custom-element" => Self::AutonomousCustomElement,
            // w2 (62)
            "body" => Self::Body,
            "article" => Self::Article,
            "section" => Self::Section,
            "nav" => Self::Nav,
            "aside" => Self::Aside,
            "header" => Self::Header,
            "footer" => Self::Footer,
            "main" => Self::Main,
            "address" => Self::Address,
            "hgroup" => Self::Hgroup,
            "search" => Self::Search,
            "h1" => Self::H1,
            "h2" => Self::H2,
            "h3" => Self::H3,
            "h4" => Self::H4,
            "h5" => Self::H5,
            "h6" => Self::H6,
            "div" => Self::Div,
            "p" => Self::P,
            "hr" => Self::Hr,
            "pre" => Self::Pre,
            "blockquote" => Self::Blockquote,
            "ol" => Self::Ol,
            "ul" => Self::Ul,
            "menu" => Self::Menu,
            "li" => Self::Li,
            "dl" => Self::Dl,
            "dt" => Self::Dt,
            "dd" => Self::Dd,
            "figure" => Self::Figure,
            "figcaption" => Self::Figcaption,
            "a" => Self::A,
            "em" => Self::Em,
            "strong" => Self::Strong,
            "small" => Self::Small,
            "s" => Self::S,
            "cite" => Self::Cite,
            "q" => Self::Q,
            "dfn" => Self::Dfn,
            "abbr" => Self::Abbr,
            "data" => Self::Data,
            "time" => Self::Time,
            "code" => Self::Code,
            "var" => Self::Var,
            "samp" => Self::Samp,
            "kbd" => Self::Kbd,
            "sub" => Self::Sub,
            "sup" => Self::Sup,
            "i" => Self::I,
            "b" => Self::B,
            "u" => Self::U,
            "mark" => Self::Mark,
            "span" => Self::Span,
            "bdi" => Self::Bdi,
            "bdo" => Self::Bdo,
            "br" => Self::Br,
            "wbr" => Self::Wbr,
            "ruby" => Self::Ruby,
            "rt" => Self::Rt,
            "rp" => Self::Rp,
            "ins" => Self::Ins,
            "del" => Self::Del,
            // w3 (22)
            "table" => Self::Table,
            "caption" => Self::Caption,
            "colgroup" => Self::Colgroup,
            "col" => Self::Col,
            "tbody" => Self::Tbody,
            "thead" => Self::Thead,
            "tfoot" => Self::Tfoot,
            "tr" => Self::Tr,
            "td" => Self::Td,
            "th" => Self::Th,
            "picture" => Self::Picture,
            "source" => Self::Source,
            "img" => Self::Img,
            "iframe" => Self::Iframe,
            "embed" => Self::Embed,
            "object" => Self::Object,
            "video" => Self::Video,
            "audio" => Self::Audio,
            "track" => Self::Track,
            "map" => Self::Map,
            "area" => Self::Area,
            "canvas" => Self::Canvas,
            // w4 (15)
            "form" => Self::Form,
            "label" => Self::Label,
            "input" => Self::Input,
            "button" => Self::Button,
            "select" => Self::Select,
            "selectedcontent" => Self::SelectedContent,
            "datalist" => Self::Datalist,
            "optgroup" => Self::Optgroup,
            "option" => Self::Option,
            "textarea" => Self::Textarea,
            "output" => Self::Output,
            "progress" => Self::Progress,
            "meter" => Self::Meter,
            "fieldset" => Self::Fieldset,
            "legend" => Self::Legend,
            // w5 (5)
            "details" => Self::Details,
            "summary" => Self::Summary,
            "dialog" => Self::Dialog,
            "svg" => Self::Svg,
            "math" => Self::Math,
            other => {
                // WHATWG potential custom element name: starts with ASCII lowercase alpha & contains '-'
                let bytes = other.as_bytes();
                if !bytes.is_empty()
                    && bytes[0].is_ascii_lowercase()
                    && bytes.contains(&b'-')
                {
                    return Some(Self::AutonomousCustomElement);
                }
                return None;
            }
        };
        Some(matched)
    }

    /// Canonical lowercase WHATWG tag name matching `docs/specs/whatwg_html_elements.json`.
    pub const fn tag_name(&self) -> &'static str {
        match *self {
            // w1 (12)
            Self::Html => "html",
            Self::Head => "head",
            Self::Title => "title",
            Self::Base => "base",
            Self::Link => "link",
            Self::Meta => "meta",
            Self::Style => "style",
            Self::Script => "script",
            Self::Noscript => "noscript",
            Self::Template => "template",
            Self::Slot => "slot",
            Self::AutonomousCustomElement => "autonomous-custom-element",
            // w2 (62)
            Self::Body => "body",
            Self::Article => "article",
            Self::Section => "section",
            Self::Nav => "nav",
            Self::Aside => "aside",
            Self::Header => "header",
            Self::Footer => "footer",
            Self::Main => "main",
            Self::Address => "address",
            Self::Hgroup => "hgroup",
            Self::Search => "search",
            Self::H1 => "h1",
            Self::H2 => "h2",
            Self::H3 => "h3",
            Self::H4 => "h4",
            Self::H5 => "h5",
            Self::H6 => "h6",
            Self::Div => "div",
            Self::P => "p",
            Self::Hr => "hr",
            Self::Pre => "pre",
            Self::Blockquote => "blockquote",
            Self::Ol => "ol",
            Self::Ul => "ul",
            Self::Menu => "menu",
            Self::Li => "li",
            Self::Dl => "dl",
            Self::Dt => "dt",
            Self::Dd => "dd",
            Self::Figure => "figure",
            Self::Figcaption => "figcaption",
            Self::A => "a",
            Self::Em => "em",
            Self::Strong => "strong",
            Self::Small => "small",
            Self::S => "s",
            Self::Cite => "cite",
            Self::Q => "q",
            Self::Dfn => "dfn",
            Self::Abbr => "abbr",
            Self::Data => "data",
            Self::Time => "time",
            Self::Code => "code",
            Self::Var => "var",
            Self::Samp => "samp",
            Self::Kbd => "kbd",
            Self::Sub => "sub",
            Self::Sup => "sup",
            Self::I => "i",
            Self::B => "b",
            Self::U => "u",
            Self::Mark => "mark",
            Self::Span => "span",
            Self::Bdi => "bdi",
            Self::Bdo => "bdo",
            Self::Br => "br",
            Self::Wbr => "wbr",
            Self::Ruby => "ruby",
            Self::Rt => "rt",
            Self::Rp => "rp",
            Self::Ins => "ins",
            Self::Del => "del",
            // w3 (22)
            Self::Table => "table",
            Self::Caption => "caption",
            Self::Colgroup => "colgroup",
            Self::Col => "col",
            Self::Tbody => "tbody",
            Self::Thead => "thead",
            Self::Tfoot => "tfoot",
            Self::Tr => "tr",
            Self::Td => "td",
            Self::Th => "th",
            Self::Picture => "picture",
            Self::Source => "source",
            Self::Img => "img",
            Self::Iframe => "iframe",
            Self::Embed => "embed",
            Self::Object => "object",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Track => "track",
            Self::Map => "map",
            Self::Area => "area",
            Self::Canvas => "canvas",
            // w4 (15)
            Self::Form => "form",
            Self::Label => "label",
            Self::Input => "input",
            Self::Button => "button",
            Self::Select => "select",
            Self::SelectedContent => "selectedcontent",
            Self::Datalist => "datalist",
            Self::Optgroup => "optgroup",
            Self::Option => "option",
            Self::Textarea => "textarea",
            Self::Output => "output",
            Self::Progress => "progress",
            Self::Meter => "meter",
            Self::Fieldset => "fieldset",
            Self::Legend => "legend",
            // w5 (5)
            Self::Details => "details",
            Self::Summary => "summary",
            Self::Dialog => "dialog",
            Self::Svg => "svg",
            Self::Math => "math",
        }
    }

    /// Returns `true` for the 13 WHATWG HTML void elements (self-closing without end tag).
    #[inline]
    pub const fn is_void(self) -> bool {
        matches!(
            self,
            Self::Area
                | Self::Base
                | Self::Br
                | Self::Col
                | Self::Embed
                | Self::Hr
                | Self::Img
                | Self::Input
                | Self::Link
                | Self::Meta
                | Self::Source
                | Self::Track
                | Self::Wbr
        )
    }

    /// Returns `true` for WHATWG raw-text elements (`<script>`, `<style>`) whose content
    /// is parsed literally up to the matching closing tag.
    #[inline]
    pub const fn is_raw_text(self) -> bool {
        matches!(self, Self::Script | Self::Style)
    }

    /// Returns `true` for WHATWG RCDATA elements (`<title>`, `<textarea>`).
    #[inline]
    pub const fn is_rcdata(self) -> bool {
        matches!(self, Self::Title | Self::Textarea)
    }

    /// Returns the disjoint parallel workstream index (`1..=5`) owning this `HtmlTag`.
    #[inline]
    pub const fn workstream(self) -> u8 {
        match self {
            Self::Html
            | Self::Head
            | Self::Title
            | Self::Base
            | Self::Link
            | Self::Meta
            | Self::Style
            | Self::Script
            | Self::Noscript
            | Self::Template
            | Self::Slot
            | Self::AutonomousCustomElement => 1,

            Self::Body
            | Self::Article
            | Self::Section
            | Self::Nav
            | Self::Aside
            | Self::Header
            | Self::Footer
            | Self::Main
            | Self::Address
            | Self::Hgroup
            | Self::Search
            | Self::H1
            | Self::H2
            | Self::H3
            | Self::H4
            | Self::H5
            | Self::H6
            | Self::Div
            | Self::P
            | Self::Hr
            | Self::Pre
            | Self::Blockquote
            | Self::Ol
            | Self::Ul
            | Self::Menu
            | Self::Li
            | Self::Dl
            | Self::Dt
            | Self::Dd
            | Self::Figure
            | Self::Figcaption
            | Self::A
            | Self::Em
            | Self::Strong
            | Self::Small
            | Self::S
            | Self::Cite
            | Self::Q
            | Self::Dfn
            | Self::Abbr
            | Self::Data
            | Self::Time
            | Self::Code
            | Self::Var
            | Self::Samp
            | Self::Kbd
            | Self::Sub
            | Self::Sup
            | Self::I
            | Self::B
            | Self::U
            | Self::Mark
            | Self::Span
            | Self::Bdi
            | Self::Bdo
            | Self::Br
            | Self::Wbr
            | Self::Ruby
            | Self::Rt
            | Self::Rp
            | Self::Ins
            | Self::Del => 2,

            Self::Table
            | Self::Caption
            | Self::Colgroup
            | Self::Col
            | Self::Tbody
            | Self::Thead
            | Self::Tfoot
            | Self::Tr
            | Self::Td
            | Self::Th
            | Self::Picture
            | Self::Source
            | Self::Img
            | Self::Iframe
            | Self::Embed
            | Self::Object
            | Self::Video
            | Self::Audio
            | Self::Track
            | Self::Map
            | Self::Area
            | Self::Canvas => 3,

            Self::Form
            | Self::Label
            | Self::Input
            | Self::Button
            | Self::Select
            | Self::SelectedContent
            | Self::Datalist
            | Self::Optgroup
            | Self::Option
            | Self::Textarea
            | Self::Output
            | Self::Progress
            | Self::Meter
            | Self::Fieldset
            | Self::Legend => 4,

            Self::Details | Self::Summary | Self::Dialog | Self::Svg | Self::Math => 5,
        }
    }
}

/// Exhaustive 22-variant WHATWG `<input type="...">` state enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputType {
    Hidden,
    Text,
    Search,
    Tel,
    Url,
    Email,
    Password,
    Date,
    Month,
    Week,
    Time,
    DatetimeLocal,
    Number,
    Range,
    Color,
    Checkbox,
    Radio,
    File,
    Submit,
    Image,
    Reset,
    Button,
}

impl InputType {
    /// Complete ordered table of all 22 `InputType` variants.
    pub const ALL: [InputType; INPUT_TYPE_COUNT] = [
        Self::Hidden,
        Self::Text,
        Self::Search,
        Self::Tel,
        Self::Url,
        Self::Email,
        Self::Password,
        Self::Date,
        Self::Month,
        Self::Week,
        Self::Time,
        Self::DatetimeLocal,
        Self::Number,
        Self::Range,
        Self::Color,
        Self::Checkbox,
        Self::Radio,
        Self::File,
        Self::Submit,
        Self::Image,
        Self::Reset,
        Self::Button,
    ];

    /// Parses an `<input type="...">` attribute ASCII-case-insensitively per WHATWG HTML,
    /// defaulting unknown or empty keywords to `InputType::Text`.
    pub fn from_attr(attr: &str) -> Self {
        Self::try_from_attr(attr).unwrap_or(Self::Text)
    }

    /// Strict ASCII-case-insensitive parser returning `None` for unrecognized `<input>` types.
    pub fn try_from_attr(attr: &str) -> Option<Self> {
        let trimmed = attr.trim();
        if trimmed.eq_ignore_ascii_case("hidden") {
            Some(Self::Hidden)
        } else if trimmed.eq_ignore_ascii_case("text") {
            Some(Self::Text)
        } else if trimmed.eq_ignore_ascii_case("search") {
            Some(Self::Search)
        } else if trimmed.eq_ignore_ascii_case("tel") {
            Some(Self::Tel)
        } else if trimmed.eq_ignore_ascii_case("url") {
            Some(Self::Url)
        } else if trimmed.eq_ignore_ascii_case("email") {
            Some(Self::Email)
        } else if trimmed.eq_ignore_ascii_case("password") {
            Some(Self::Password)
        } else if trimmed.eq_ignore_ascii_case("date") {
            Some(Self::Date)
        } else if trimmed.eq_ignore_ascii_case("month") {
            Some(Self::Month)
        } else if trimmed.eq_ignore_ascii_case("week") {
            Some(Self::Week)
        } else if trimmed.eq_ignore_ascii_case("time") {
            Some(Self::Time)
        } else if trimmed.eq_ignore_ascii_case("datetime-local") {
            Some(Self::DatetimeLocal)
        } else if trimmed.eq_ignore_ascii_case("number") {
            Some(Self::Number)
        } else if trimmed.eq_ignore_ascii_case("range") {
            Some(Self::Range)
        } else if trimmed.eq_ignore_ascii_case("color") {
            Some(Self::Color)
        } else if trimmed.eq_ignore_ascii_case("checkbox") {
            Some(Self::Checkbox)
        } else if trimmed.eq_ignore_ascii_case("radio") {
            Some(Self::Radio)
        } else if trimmed.eq_ignore_ascii_case("file") {
            Some(Self::File)
        } else if trimmed.eq_ignore_ascii_case("submit") {
            Some(Self::Submit)
        } else if trimmed.eq_ignore_ascii_case("image") {
            Some(Self::Image)
        } else if trimmed.eq_ignore_ascii_case("reset") {
            Some(Self::Reset)
        } else if trimmed.eq_ignore_ascii_case("button") {
            Some(Self::Button)
        } else {
            None
        }
    }

    /// Canonical lowercase `type` attribute keyword.
    pub const fn attr_name(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::Text => "text",
            Self::Search => "search",
            Self::Tel => "tel",
            Self::Url => "url",
            Self::Email => "email",
            Self::Password => "password",
            Self::Date => "date",
            Self::Month => "month",
            Self::Week => "week",
            Self::Time => "time",
            Self::DatetimeLocal => "datetime-local",
            Self::Number => "number",
            Self::Range => "range",
            Self::Color => "color",
            Self::Checkbox => "checkbox",
            Self::Radio => "radio",
            Self::File => "file",
            Self::Submit => "submit",
            Self::Image => "image",
            Self::Reset => "reset",
            Self::Button => "button",
        }
    }
}

/// Exhaustive 26-variant SVG 2.0 Core analytical subset enum (`w5_interactive_foreign.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SvgCoreTag {
    Svg,
    G,
    Defs,
    Use,
    Symbol,
    Path,
    Rect,
    Circle,
    Ellipse,
    Line,
    Polyline,
    Polygon,
    Text,
    Tspan,
    TextPath,
    LinearGradient,
    RadialGradient,
    Stop,
    ClipPath,
    Mask,
    Pattern,
    Title,
    Desc,
    View,
    A,
    Style,
}

impl SvgCoreTag {
    /// Complete ordered table of all 26 `SvgCoreTag` variants.
    pub const ALL: [SvgCoreTag; SVG_CORE_TAG_COUNT] = [
        Self::Svg,
        Self::G,
        Self::Defs,
        Self::Use,
        Self::Symbol,
        Self::Path,
        Self::Rect,
        Self::Circle,
        Self::Ellipse,
        Self::Line,
        Self::Polyline,
        Self::Polygon,
        Self::Text,
        Self::Tspan,
        Self::TextPath,
        Self::LinearGradient,
        Self::RadialGradient,
        Self::Stop,
        Self::ClipPath,
        Self::Mask,
        Self::Pattern,
        Self::Title,
        Self::Desc,
        Self::View,
        Self::A,
        Self::Style,
    ];

    /// Parses an SVG tag name ASCII-case-insensitively (supporting both canonical camelCase
    /// such as `linearGradient`/`clipPath`/`textPath` and HTML-lowercased spellings).
    pub fn from_str_case_insensitive(tag: &str) -> Option<Self> {
        if tag.eq_ignore_ascii_case("svg") {
            Some(Self::Svg)
        } else if tag.eq_ignore_ascii_case("g") {
            Some(Self::G)
        } else if tag.eq_ignore_ascii_case("defs") {
            Some(Self::Defs)
        } else if tag.eq_ignore_ascii_case("use") {
            Some(Self::Use)
        } else if tag.eq_ignore_ascii_case("symbol") {
            Some(Self::Symbol)
        } else if tag.eq_ignore_ascii_case("path") {
            Some(Self::Path)
        } else if tag.eq_ignore_ascii_case("rect") {
            Some(Self::Rect)
        } else if tag.eq_ignore_ascii_case("circle") {
            Some(Self::Circle)
        } else if tag.eq_ignore_ascii_case("ellipse") {
            Some(Self::Ellipse)
        } else if tag.eq_ignore_ascii_case("line") {
            Some(Self::Line)
        } else if tag.eq_ignore_ascii_case("polyline") {
            Some(Self::Polyline)
        } else if tag.eq_ignore_ascii_case("polygon") {
            Some(Self::Polygon)
        } else if tag.eq_ignore_ascii_case("text") {
            Some(Self::Text)
        } else if tag.eq_ignore_ascii_case("tspan") {
            Some(Self::Tspan)
        } else if tag.eq_ignore_ascii_case("textpath") {
            Some(Self::TextPath)
        } else if tag.eq_ignore_ascii_case("lineargradient") {
            Some(Self::LinearGradient)
        } else if tag.eq_ignore_ascii_case("radialgradient") {
            Some(Self::RadialGradient)
        } else if tag.eq_ignore_ascii_case("stop") {
            Some(Self::Stop)
        } else if tag.eq_ignore_ascii_case("clippath") {
            Some(Self::ClipPath)
        } else if tag.eq_ignore_ascii_case("mask") {
            Some(Self::Mask)
        } else if tag.eq_ignore_ascii_case("pattern") {
            Some(Self::Pattern)
        } else if tag.eq_ignore_ascii_case("title") {
            Some(Self::Title)
        } else if tag.eq_ignore_ascii_case("desc") {
            Some(Self::Desc)
        } else if tag.eq_ignore_ascii_case("view") {
            Some(Self::View)
        } else if tag.eq_ignore_ascii_case("a") {
            Some(Self::A)
        } else if tag.eq_ignore_ascii_case("style") {
            Some(Self::Style)
        } else {
            None
        }
    }

    /// Canonical SVG 2.0 tag name.
    pub const fn tag_name(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::G => "g",
            Self::Defs => "defs",
            Self::Use => "use",
            Self::Symbol => "symbol",
            Self::Path => "path",
            Self::Rect => "rect",
            Self::Circle => "circle",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::Polyline => "polyline",
            Self::Polygon => "polygon",
            Self::Text => "text",
            Self::Tspan => "tspan",
            Self::TextPath => "textPath",
            Self::LinearGradient => "linearGradient",
            Self::RadialGradient => "radialGradient",
            Self::Stop => "stop",
            Self::ClipPath => "clipPath",
            Self::Mask => "mask",
            Self::Pattern => "pattern",
            Self::Title => "title",
            Self::Desc => "desc",
            Self::View => "view",
            Self::A => "a",
            Self::Style => "style",
        }
    }
}

/// Exhaustive 28-variant MathML Core analytical subset enum (`w5_interactive_foreign.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MathCoreTag {
    Math,
    Mi,
    Mn,
    Mo,
    Mtext,
    Mspace,
    Ms,
    Mrow,
    Mfrac,
    Msqrt,
    Mroot,
    Mstyle,
    Merror,
    Mpadded,
    Mphantom,
    Msub,
    Msup,
    Msubsup,
    Munder,
    Mover,
    Munderover,
    Mmultiscripts,
    Mprescripts,
    Mtable,
    Mtr,
    Mtd,
    Semantics,
    Annotation,
}

impl MathCoreTag {
    /// Complete ordered table of all 28 `MathCoreTag` variants.
    pub const ALL: [MathCoreTag; MATH_CORE_TAG_COUNT] = [
        Self::Math,
        Self::Mi,
        Self::Mn,
        Self::Mo,
        Self::Mtext,
        Self::Mspace,
        Self::Ms,
        Self::Mrow,
        Self::Mfrac,
        Self::Msqrt,
        Self::Mroot,
        Self::Mstyle,
        Self::Merror,
        Self::Mpadded,
        Self::Mphantom,
        Self::Msub,
        Self::Msup,
        Self::Msubsup,
        Self::Munder,
        Self::Mover,
        Self::Munderover,
        Self::Mmultiscripts,
        Self::Mprescripts,
        Self::Mtable,
        Self::Mtr,
        Self::Mtd,
        Self::Semantics,
        Self::Annotation,
    ];

    /// Parses a lowercase MathML Core tag name.
    pub fn from_str_lowercase(tag: &str) -> Option<Self> {
        let matched = match tag {
            "math" => Self::Math,
            "mi" => Self::Mi,
            "mn" => Self::Mn,
            "mo" => Self::Mo,
            "mtext" => Self::Mtext,
            "mspace" => Self::Mspace,
            "ms" => Self::Ms,
            "mrow" => Self::Mrow,
            "mfrac" => Self::Mfrac,
            "msqrt" => Self::Msqrt,
            "mroot" => Self::Mroot,
            "mstyle" => Self::Mstyle,
            "merror" => Self::Merror,
            "mpadded" => Self::Mpadded,
            "mphantom" => Self::Mphantom,
            "msub" => Self::Msub,
            "msup" => Self::Msup,
            "msubsup" => Self::Msubsup,
            "munder" => Self::Munder,
            "mover" => Self::Mover,
            "munderover" => Self::Munderover,
            "mmultiscripts" => Self::Mmultiscripts,
            "mprescripts" => Self::Mprescripts,
            "mtable" => Self::Mtable,
            "mtr" => Self::Mtr,
            "mtd" => Self::Mtd,
            "semantics" => Self::Semantics,
            "annotation" => Self::Annotation,
            _ => return None,
        };
        Some(matched)
    }

    /// Canonical lowercase MathML Core tag name.
    pub const fn tag_name(self) -> &'static str {
        match self {
            Self::Math => "math",
            Self::Mi => "mi",
            Self::Mn => "mn",
            Self::Mo => "mo",
            Self::Mtext => "mtext",
            Self::Mspace => "mspace",
            Self::Ms => "ms",
            Self::Mrow => "mrow",
            Self::Mfrac => "mfrac",
            Self::Msqrt => "msqrt",
            Self::Mroot => "mroot",
            Self::Mstyle => "mstyle",
            Self::Merror => "merror",
            Self::Mpadded => "mpadded",
            Self::Mphantom => "mphantom",
            Self::Msub => "msub",
            Self::Msup => "msup",
            Self::Msubsup => "msubsup",
            Self::Munder => "munder",
            Self::Mover => "mover",
            Self::Munderover => "munderover",
            Self::Mmultiscripts => "mmultiscripts",
            Self::Mprescripts => "mprescripts",
            Self::Mtable => "mtable",
            Self::Mtr => "mtr",
            Self::Mtd => "mtd",
            Self::Semantics => "semantics",
            Self::Annotation => "annotation",
        }
    }
}

/// Unified normative element/control discriminator bridging 116 `HtmlTag` + 22 `InputType`
/// + 26 `SvgCoreTag` + 28 `MathCoreTag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VuxElementKind {
    Html(HtmlTag),
    Input(InputType),
    Svg(SvgCoreTag),
    Math(MathCoreTag),
}

impl VuxElementKind {
    /// Canonical tag or `<input>` control keyword name.
    pub const fn tag_name(self) -> &'static str {
        match self {
            Self::Html(t) => t.tag_name(),
            Self::Input(i) => i.attr_name(),
            Self::Svg(s) => s.tag_name(),
            Self::Math(m) => m.tag_name(),
        }
    }
}

/// Pure-Rust zero-dependency bitflags for the 7 normative 2025/2026 interactive HTML APIs:
/// `is=""`, `popover`, `commandfor`, `contenteditable`, `switch`, `draggable`, `HTMLMediaElement`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct InteractiveApiFlag(pub u16);

impl InteractiveApiFlag {
    pub const NONE: Self = Self(0);
    /// Customized built-in element (`is="my-button"`).
    pub const IS_CUSTOMIZED_BUILTIN: Self = Self(1 << 0);
    /// Popover API (`popover`, `popovertarget`, `popovertargetaction`).
    pub const POPOVER: Self = Self(1 << 1);
    /// Invoker Commands API (`command`, `commandfor`).
    pub const COMMANDFOR: Self = Self(1 << 2);
    /// Inline rich/plain text editing (`contenteditable`).
    pub const CONTENTEDITABLE: Self = Self(1 << 3);
    /// Native toggle switch (`<input type="checkbox" switch>`).
    pub const SWITCH: Self = Self(1 << 4);
    /// Drag-and-drop interaction (`draggable="true"`).
    pub const DRAGGABLE: Self = Self(1 << 5);
    /// Media playback state machine (`<audio>` / `<video>` `HTMLMediaElement`).
    pub const HTML_MEDIA_ELEMENT: Self = Self(1 << 6);

    /// Combined mask of all 7 normative 2025/2026 interactive API flags.
    pub const ALL: Self = Self(0x007F);

    #[inline]
    pub const fn bits(self) -> u16 {
        self.0
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Detects all active 2025/2026 interactive API flags on an HTML element & its attributes.
    pub fn from_html_attrs(tag: HtmlTag, attrs: &BTreeMap<String, String>) -> Self {
        let mut flags = Self::NONE;

        if let Some(is_val) = attrs.get("is")
            && !is_val.trim().is_empty()
        {
            flags.insert(Self::IS_CUSTOMIZED_BUILTIN);
        }

        if attrs.contains_key("popover")
            || attrs.contains_key("popovertarget")
            || attrs.contains_key("popovertargetaction")
        {
            flags.insert(Self::POPOVER);
        }

        if attrs.contains_key("commandfor") || attrs.contains_key("command") {
            flags.insert(Self::COMMANDFOR);
        }

        if let Some(ce) = attrs.get("contenteditable") {
            let v = ce.trim();
            if v.is_empty()
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("plaintext-only")
            {
                flags.insert(Self::CONTENTEDITABLE);
            }
        }

        if tag == HtmlTag::Input
            && attrs.contains_key("switch")
            && InputType::from_attr(attrs.get("type").map_or("text", String::as_str))
                == InputType::Checkbox
        {
            flags.insert(Self::SWITCH);
        }

        if let Some(drag) = attrs.get("draggable")
            && drag.trim().eq_ignore_ascii_case("true")
        {
            flags.insert(Self::DRAGGABLE);
        }

        if matches!(tag, HtmlTag::Audio | HtmlTag::Video) {
            flags.insert(Self::HTML_MEDIA_ELEMENT);
        }

        flags
    }
}
