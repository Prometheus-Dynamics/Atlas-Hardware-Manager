// Lightweight zero-dependency syntax highlighter for Prometheus Dynamics Documentation.
// Supports java, cpp, c, python, rust, bash/sh, json, toml, cmake.

function esc(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

const KEYWORDS: Record<string, Set<string>> = {
  java: new Set([
    "package", "import", "public", "private", "protected", "class", "interface", "enum", "final",
    "static", "void", "return", "if", "else", "for", "while", "try", "catch", "throw", "new",
    "this", "super", "extends", "implements", "boolean", "double", "int", "long", "float", "var",
    "true", "false", "null", "continue", "break", "record",
  ]),
  cpp: new Set([
    "include", "pragma", "once", "namespace", "class", "struct", "enum", "public", "private",
    "protected", "template", "typename", "constexpr", "const", "auto", "void", "double", "int",
    "bool", "size_t", "uint32_t", "uint64_t", "int32_t", "return", "if", "else", "for", "while",
    "try", "catch", "throw", "true", "false", "nullptr", "explicit", "noexcept", "inline",
    "override", "default", "continue", "break", "using", "static",
  ]),
  c: new Set([
    "include", "define", "struct", "typedef", "enum", "const", "void", "double", "int", "long",
    "char", "bool", "return", "if", "else", "for", "while", "true", "false", "NULL", "static",
    "sizeof", "uint32_t", "uint64_t", "int32_t", "continue", "break",
  ]),
  python: new Set([
    "from", "import", "as", "class", "def", "return", "if", "elif", "else", "for", "in", "while",
    "try", "except", "raise", "with", "pass", "continue", "break", "and", "or", "not", "is",
    "None", "True", "False", "assert", "self", "lambda", "async", "await", "yield",
  ]),
  rust: new Set([
    "use", "pub", "fn", "let", "mut", "struct", "enum", "impl", "trait", "for", "in", "if",
    "else", "match", "while", "loop", "return", "continue", "break", "const", "static", "type",
    "where", "as", "ref", "move", "async", "await", "true", "false", "self", "Self", "mod",
    "crate", "f64", "f32", "i32", "u32", "u64", "usize", "bool", "str",
  ]),
  bash: new Set([
    "if", "then", "else", "fi", "for", "do", "done", "while", "case", "esac", "export", "local",
    "sudo", "atlas", "styx-record", "orion-ctl", "pip", "cargo", "cmake", "git",
  ]),
  cmake: new Set([
    "cmake_minimum_required", "project", "set", "find_package", "add_executable", "add_library",
    "target_link_libraries", "target_include_directories", "REQUIRED", "PRIVATE", "PUBLIC", "VERSION",
  ]),
};

export function highlightCode(code: string, rawLang: string): string {
  const lang = rawLang.toLowerCase();

  if (lang === "json") {
    return code.replace(
      /("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\/\/[^\n]*/g,
      (m, str, colon, kw) => {
        if (m.startsWith("//")) return `<span class="tok-com">${esc(m)}</span>`;
        if (str) {
          const cls = colon ? "tok-key" : "tok-str";
          return `<span class="${cls}">${esc(str)}</span>${colon ?? ""}`;
        }
        if (kw) return `<span class="tok-kw">${esc(kw)}</span>`;
        return `<span class="tok-num">${esc(m)}</span>`;
      },
    );
  }

  if (lang === "toml") {
    return code
      .split("\n")
      .map((line) => {
        if (/^\s*#/.test(line)) return `<span class="tok-com">${esc(line)}</span>`;
        if (/^\s*\[.*\]\s*$/.test(line)) return `<span class="tok-type">${esc(line)}</span>`;
        return line.replace(
          /^(\s*[A-Za-z0-9_.-]+)(\s*=\s*)(.*)$/,
          (_m, k: string, eq: string, v: string) => {
            const hv = v.replace(
              /("(?:\\.|[^"\\])*")|\b(true|false)\b|\b\d+(?:\.\d+)?\b|#.*$/g,
              (t, s, b) => {
                if (t.startsWith("#")) return `<span class="tok-com">${esc(t)}</span>`;
                if (s) return `<span class="tok-str">${esc(s)}</span>`;
                if (b) return `<span class="tok-kw">${esc(b)}</span>`;
                return `<span class="tok-num">${esc(t)}</span>`;
              },
            );
            return `<span class="tok-key">${esc(k)}</span>${esc(eq)}${hv}`;
          },
        );
      })
      .join("\n");
  }

  const keySet =
    lang === "sh" || lang === "shell"
      ? KEYWORDS.bash!
      : KEYWORDS[lang] ?? KEYWORDS.java!;
  const hashComments = lang === "python" || lang === "bash" || lang === "sh" || lang === "shell" || lang === "cmake";
  const slashComments = !hashComments;

  const rx = new RegExp(
    [
      slashComments ? `(\\/\\/[^\\n]*|\\/\\*[\\s\\S]*?\\*\\/)` : `(#[^\\n]*)`,
      `("(?:\\\\.|[^"\\\\])*"|'(?:\\\\.|[^'\\\\])*')`,
      `(@[A-Za-z_][A-Za-z0-9_]*|#\\s*(?:include|pragma|define)\\b|<[a-zA-Z0-9_/.+-]+>)`,
      `\\b(0x[0-9a-fA-F_]+|\\d+(?:_\\d+)*(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)\\b`,
      `\\b([A-Za-z_][A-Za-z0-9_]*)\\b(\\s*\\()?`,
    ].join("|"),
    "g",
  );

  let out = "";
  let lastIdx = 0;
  let match: RegExpExecArray | null;
  while ((match = rx.exec(code)) !== null) {
    if (match.index > lastIdx) out += esc(code.slice(lastIdx, match.index));
    const [full, com, str, ann, num, ident, paren] = match;
    if (com) {
      out += `<span class="tok-com">${esc(com)}</span>`;
    } else if (str) {
      out += `<span class="tok-str">${esc(str)}</span>`;
    } else if (ann) {
      out += `<span class="tok-ann">${esc(ann)}</span>`;
    } else if (num) {
      out += `<span class="tok-num">${esc(num)}</span>`;
    } else if (ident) {
      if (keySet.has(ident)) {
        out += `<span class="tok-kw">${esc(ident)}</span>${esc(paren ?? "")}`;
      } else if (/^[A-Z][A-Za-z0-9_]*$/.test(ident)) {
        out += `<span class="tok-type">${esc(ident)}</span>${esc(paren ?? "")}`;
      } else if (paren) {
        out += `<span class="tok-fn">${esc(ident)}</span>${esc(paren)}`;
      } else {
        out += esc(full);
      }
    } else {
      out += esc(full);
    }
    lastIdx = match.index + full.length;
  }
  if (lastIdx < code.length) out += esc(code.slice(lastIdx));
  return out;
}
