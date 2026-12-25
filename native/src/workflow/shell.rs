//! The paths a shell command visibly writes, read from its text for the write gate's pre-check.
//!
//! A guard rail, not a protection: it reads the common forms (redirections, `tee`, in-place
//! editors, file commands, links, a few git commands) through lists, pipelines, compound commands,
//! wrappers, `cd` and one level of `sh -c` and `$( )`. What it cannot read (variables, interpreter
//! code, programs not in its table) is left out, so the gate allows it. Pure: no I/O, no regex.
//! Iterative and bounded: one depth cap for every kind of nesting, a cap on targets and on brace
//! words, so no input can make it recurse or run long.

use crate::core::paths::project_env;
use crate::workflow::gate_command::{is_dfw, mentions, Arg, Calls, Folder, MAX_PATH};

/// Deepest nesting of any kind (`{ }`, `( )`, `$( )`, backquotes, `if`, `case`, loops, ...).
pub const MAX_DEPTH: usize = 32;
/// Most write targets read from one command; past it the rest is not checked.
pub const MAX_TARGETS: usize = 1000;
/// Most words one brace word expands to; past it the word is decided as its literal folder.
pub const MAX_BRACE_WORDS: usize = 64;
/// Most characters one brace word's expansion may hold in all; past it, as for
/// [`MAX_BRACE_WORDS`]. Keeps a long word with many groups from using a lot of memory.
pub const MAX_BRACE_CHARS: usize = 65_536;
/// Most working directories a command's `cd`s may leave open.
pub const MAX_DIRS: usize = 8;
/// Most `$( )` whose end is looked for twice: each such look may read to the end of the text.
const MAX_UNFINISHED: usize = 8;

/// How a target is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One path.
    File,
    /// A folder written as a whole (removed, moved, copied into recursively): every path under it.
    Folder,
    /// A folder a command copies, moves or links files into whose names it cannot read (a glob
    /// or a variable source): any path under it may be written, but the folder itself is not
    /// replaced.
    Into,
    /// The path's own entry: removed (`rm`, `unlink`), replaced without following a link (`ln -n`,
    /// `mv -T`, ...), or its mode, owner or flags changed (`chmod` without `-R`). A protected
    /// folder, or one that holds it, is refused to it as to a folder written as a whole.
    Entry,
}

/// One path a command writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The path as the shell would see it (quotes removed, `~` expanded, the base folder of
    /// `git -C`, `env -C` or `sudo -D` joined).
    pub word: String,
    /// What writes it: `redirection`, `tee`, `sed -i`, `rm -r`, ...
    pub how: String,
    pub kind: Kind,
    /// Folders the word is relative to: `""` is the shell's starting folder. More than one when a
    /// `cd` may or may not have happened.
    pub dirs: Vec<String>,
    /// The word holds an unexpanded glob or brace (`*`, `?`, `[`, `{`).
    pub glob: bool,
    /// A copy or move destination: the names of its sources, decided as `<word>/<name>` when the
    /// destination is a folder.
    pub sources: Vec<String>,
    /// The destination is a folder for sure (a trailing `/`, several sources, `-t`).
    pub into_folder: bool,
    /// A recursive copy writes the destination folder itself: a source's contents (`src/`) or
    /// `-T`, rather than `<destination>/<name>`.
    pub contents: bool,
}

/// What [`read`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub targets: Vec<Target>,
    /// More than [`MAX_TARGETS`] targets: the rest were not read.
    pub capped: bool,
    /// A NUL outside quotes: the text is not a shell command.
    pub nul: bool,
    /// The reading stopped before the end (unclosed quote, `$(` or heredoc, nesting too deep).
    pub stopped: bool,
    /// It stopped because the nesting is deeper than [`MAX_DEPTH`].
    pub too_deep: bool,
    /// A relative path is written after a `cd` to a wildcard (`cd s*`): its folder is not known.
    pub unknown_folder: bool,
    /// The dfw commands that record the user's decision, or may.
    pub calls: Calls,
}

/// Text to read, with where its shell starts.
struct Work {
    text: String,
    level: u8,
    at: Here,
}

/// Where a command runs, as far as the text says.
#[derive(Debug, Clone)]
struct Here {
    /// The folders it may be in, relative to the shell's starting one.
    dirs: Vec<String>,
    /// A `cd` the reader could not follow came before: `dirs` may miss the real folder. Write
    /// targets are decided under `dirs` all the same; a dfw command's project is not guessed.
    lost: bool,
    /// That `cd` was to a wildcard.
    wild: bool,
    /// More folders a dfw command may run in: where the shell was before a group, a function or a
    /// condition whose `cd`s may not hold after it. Write targets are not decided under these.
    also: Vec<String>,
    /// A project variable was set for the commands that follow (`export DFW_PROJECT_DIR=...`).
    project_set: bool,
}

impl Here {
    /// After a group that may have run in a shell of its own, or not at all: where it leads to,
    /// or still where the shell was before it.
    fn or(&mut self, before: &Here) {
        self.lost |= before.lost;
        self.wild |= before.wild;
        for dir in before.dirs.iter().chain(&before.also) {
            self.add(dir.clone());
        }
    }

    /// One more folder it may be; past the cap the folder counts as one that cannot be read.
    fn add(&mut self, dir: String) {
        if self.dirs.contains(&dir) || self.also.contains(&dir) {
            return;
        }
        if self.also.len() < MAX_DIRS {
            self.also.push(dir);
        } else {
            self.lost = true;
        }
    }
}

/// The write targets of `command`. `home` expands an unquoted leading `~`.
pub fn read(command: &str, home: &str) -> Reading {
    let mut out = Reading::default();
    // Work list instead of recursion: the command, then the bodies of `$( )`, `sh -c` and heredocs
    // fed to a shell, each read once (level 1 is never read again).
    let mut work = vec![Work {
        text: command.to_string(),
        level: 0,
        at: Here {
            dirs: vec![String::new()],
            lost: false,
            wild: false,
            also: Vec::new(),
            project_set: false,
        },
    }];
    while let Some(Work { text, level, at }) = work.pop() {
        let mut reader = Reader::new(&text, home, level, at, &mut out);
        reader.run();
        let more = std::mem::take(&mut reader.queued);
        if level == 0 {
            work.extend(
                more.into_iter()
                    .map(|(text, at)| Work { text, level: 1, at }),
            );
        }
        if out.capped || out.nul {
            break;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Words
// ---------------------------------------------------------------------------------------------

/// A shell word: its characters with whether each was quoted, and what made it unreadable.
#[derive(Debug, Clone, Default)]
struct Word {
    chars: Vec<(char, bool)>,
    /// Holds a variable, a substitution or another expansion the reader does not do.
    dynamic: bool,
    /// Bodies of `$( )`, backquotes and process substitutions inside the word.
    bodies: Vec<String>,
}

impl Word {
    fn text(&self) -> String {
        self.chars.iter().map(|(c, _)| c).collect()
    }

    /// The word with its quotes removed, when nothing in it is dynamic: how the shell names a
    /// program (`\rm`, `"rm"` and `r\m` all run `rm`).
    fn literal(&self) -> Option<String> {
        (!self.dynamic).then(|| self.text())
    }

    /// Plain text with nothing quoted or dynamic: a reserved word, an operator-like word.
    fn bare(&self) -> Option<String> {
        (!self.dynamic && self.chars.iter().all(|(_, q)| !q)).then(|| self.text())
    }
}

#[derive(Debug, Clone)]
enum Tok {
    Word(Word),
    Op(&'static str),
    /// A redirection operator (an fd number or `{name}` before it is dropped).
    Redir(&'static str),
    /// A heredoc whose body will be `heredocs[index]` once its line ends.
    Heredoc(usize),
    Newline,
    End,
}

// ---------------------------------------------------------------------------------------------
// Scanner
// ---------------------------------------------------------------------------------------------

struct Scanner {
    chars: Vec<char>,
    at: usize,
    /// Heredocs waiting for the end of their line: delimiter, strip leading tabs, index.
    pending: Vec<(String, bool, usize)>,
    heredocs: Vec<Option<String>>,
    stopped: bool,
    /// A construct was nested deeper than [`MAX_DEPTH`].
    too_deep: bool,
    nul: bool,
    /// Where the last token started.
    from: usize,
    /// How often [`Scanner::commands`] found no end.
    unfinished: usize,
}

impl Scanner {
    fn new(text: &str) -> Self {
        Scanner {
            chars: text.chars().collect(),
            at: 0,
            pending: Vec::new(),
            heredocs: Vec::new(),
            stopped: false,
            too_deep: false,
            nul: false,
            from: 0,
            unfinished: 0,
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn starts(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(i, c)| self.peek(i) == Some(c))
    }

    fn stop(&mut self) -> Tok {
        self.stopped = true;
        Tok::End
    }

    /// At a backslash or a quote: go to the last character of what it quotes. `false` for any
    /// other character.
    fn skip_quoted(&mut self, c: char) -> bool {
        match c {
            '\\' => self.at += 1,
            '\'' => {
                self.at += 1;
                while self.peek(0).is_some_and(|c| c != '\'') {
                    self.at += 1;
                }
            }
            '"' => {
                self.at += 1;
                while let Some(c) = self.peek(0) {
                    if c == '\\' {
                        self.at += 1;
                    } else if c == '"' {
                        break;
                    }
                    self.at += 1;
                }
            }
            _ => return false,
        }
        true
    }

    /// The text up to the `close` that ends a construct opened just before `self.at`, nesting
    /// counted for `open`; quotes skipped. `None` when it never closes or nests too deep.
    fn balanced(&mut self, open: char, close: char) -> Option<String> {
        let start = self.at;
        let mut depth = 1usize;
        while let Some(c) = self.peek(0) {
            if !self.skip_quoted(c) {
                if c == open {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        self.too_deep = true;
                        return None;
                    }
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        let body: String = self.chars[start..self.at].iter().collect();
                        self.at += 1;
                        return Some(body);
                    }
                }
            }
            self.at += 1;
        }
        None
    }

    /// The commands of a `$( )` or `<( )` opened just before `self.at`. Read with comments and
    /// heredoc bodies as text; when that finds no end, by quotes and parentheses alone.
    fn substitution(&mut self) -> Option<String> {
        let start = self.at;
        if self.unfinished < MAX_UNFINISHED {
            if let Some(body) = self.commands() {
                return Some(body);
            }
            self.unfinished += 1;
            self.at = start;
        }
        self.balanced('(', ')')
    }

    /// [`Self::balanced`] for commands: an apostrophe in a comment or in a heredoc
    /// (`$(cat <<'EOF'` ... `don't`) opens nothing, and a `$( )` in double quotes has quotes of its
    /// own.
    fn commands(&mut self) -> Option<String> {
        let start = self.at;
        // What is open, innermost last: `(` or `"`.
        let mut open = vec!['('];
        // Heredocs waiting for the end of their line, and how deep arithmetic `((` opened.
        let mut heredocs: Vec<(String, bool)> = Vec::new();
        let mut arithmetic: Option<usize> = None;
        while let Some(c) = self.peek(0) {
            let quoted = open.last() == Some(&'"');
            let command = !quoted && arithmetic.is_none();
            match c {
                '$' if self.peek(1) == Some('{') => {
                    self.at += 2;
                    self.balanced('{', '}')?;
                    continue;
                }
                '"' if quoted => {
                    open.pop();
                }
                '"' => open.push('"'),
                '$' if quoted && self.peek(1) == Some('(') => {
                    self.at += 1;
                    open.push('(');
                }
                '\\' => self.at += 1,
                _ if quoted => {}
                '#' if command && (self.at == start || self.after_blank()) => {
                    while self.peek(1).is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                '<' if command && self.starts("<<<") => self.at += 2,
                '<' if command && self.starts("<<") => {
                    heredocs.push(self.heredoc_head()?);
                    continue;
                }
                '\n' if !heredocs.is_empty() => {
                    self.at += 1;
                    for (delim, strip) in std::mem::take(&mut heredocs) {
                        self.heredoc_body(&delim, strip, true)?;
                    }
                    continue;
                }
                '(' => {
                    open.push('(');
                    if arithmetic.is_none() && self.peek(1) == Some('(') {
                        arithmetic = Some(open.len());
                    }
                }
                ')' => {
                    if arithmetic == Some(open.len()) {
                        arithmetic = None;
                    }
                    open.pop();
                    if open.is_empty() {
                        let body: String = self.chars[start..self.at].iter().collect();
                        self.at += 1;
                        return Some(body);
                    }
                }
                c => {
                    self.skip_quoted(c);
                }
            }
            if open.len() > MAX_DEPTH {
                self.too_deep = true;
                return None;
            }
            self.at += 1;
        }
        None
    }

    /// The character before this one ends a word: a `#` here starts a comment.
    fn after_blank(&self) -> bool {
        self.at
            .checked_sub(1)
            .and_then(|i| self.chars.get(i))
            .is_some_and(|c| " \t\n;&|()".contains(*c))
    }

    /// At `<<` or `<<-`: the heredoc's delimiter without its quotes, and whether leading tabs are
    /// stripped. `None` when there is none, or its quote never closes. The shell expands nothing
    /// in a delimiter.
    fn heredoc_head(&mut self) -> Option<(String, bool)> {
        self.at += 2;
        let strip = self.peek(0) == Some('-');
        self.at += usize::from(strip);
        while matches!(self.peek(0), Some(' ' | '\t')) {
            self.at += 1;
        }
        let mut delim = String::new();
        let mut quote: Option<char> = None;
        let start = self.at;
        while let Some(c) = self.peek(0) {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some('"') | None, '\\') => {
                    self.at += 1;
                    match self.peek(0) {
                        // A line continuation: neither character is in the delimiter.
                        Some('\n') | None => {}
                        Some(next) => {
                            // In double quotes a backslash stays, except before these.
                            if quote.is_some() && !matches!(next, '$' | '`' | '"' | '\\') {
                                delim.push('\\');
                            }
                            delim.push(next);
                        }
                    }
                }
                // `$'E'` and `$"E"` are quotes too.
                (None, '$') if matches!(self.peek(1), Some('\'' | '"')) => {}
                (None, '\'' | '"') => quote = Some(c),
                (None, ' ' | '\t' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>') => break,
                _ => delim.push(c),
            }
            self.at += 1;
        }
        (quote.is_none() && self.at > start).then_some((delim, strip))
    }

    /// The lines up to the one that is `delim`. `None` when it never comes. In a substitution
    /// bash also takes `EOF)`, where the `)` ends the substitution.
    fn heredoc_body(&mut self, delim: &str, strip: bool, substitution: bool) -> Option<String> {
        let mut body = String::new();
        loop {
            if self.at >= self.chars.len() {
                return None;
            }
            let start = self.at;
            while self.peek(0).is_some_and(|c| c != '\n') {
                self.at += 1;
            }
            let line: String = self.chars[start..self.at].iter().collect();
            let check = if strip {
                line.trim_start_matches('\t')
            } else {
                &line
            };
            if check == delim {
                self.at += 1;
                return Some(body);
            }
            if let Some(after) = check.strip_prefix(delim).filter(|_| substitution) {
                if after.starts_with(')') {
                    self.at -= after.chars().count();
                    return Some(body);
                }
            }
            self.at += 1;
            body.push_str(check);
            body.push('\n');
        }
    }

    /// The body of a backquote substitution, up to the next unescaped backquote.
    fn backquoted(&mut self) -> Option<String> {
        let start = self.at;
        while let Some(c) = self.peek(0) {
            if c == '\\' {
                self.at += 2;
                continue;
            }
            if c == '`' {
                let body: String = self.chars[start..self.at].iter().collect();
                self.at += 1;
                return Some(body);
            }
            self.at += 1;
        }
        None
    }

    /// After `$`: a substitution, an expansion or a plain `$`. `None` stops the reading.
    fn dollar(&mut self, word: &mut Word, quoted: bool) -> Option<()> {
        match self.peek(1) {
            Some('(') if self.peek(2) == Some('(') => {
                self.at += 3;
                self.balanced('(', ')')?;
                // The second `)` of `))`.
                if self.peek(0) == Some(')') {
                    self.at += 1;
                }
                word.dynamic = true;
            }
            Some('(') => {
                self.at += 2;
                word.bodies.push(self.substitution()?);
                word.dynamic = true;
            }
            Some('{') => {
                self.at += 2;
                self.balanced('{', '}')?;
                word.dynamic = true;
            }
            Some('\'') if !quoted => {
                // ANSI-C quoting: literal unless it holds an escape.
                self.at += 2;
                loop {
                    match self.peek(0)? {
                        '\'' => break,
                        '\\' => {
                            word.dynamic = true;
                            self.at += 1;
                        }
                        c => word.chars.push((c, true)),
                    }
                    self.at += 1;
                }
                self.at += 1;
            }
            Some(c) if c.is_ascii_alphanumeric() || "_?#@*!$-".contains(c) => {
                self.at += 2;
                while self
                    .peek(0)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    self.at += 1;
                }
                word.dynamic = true;
            }
            _ => {
                word.chars.push(('$', quoted));
                self.at += 1;
            }
        }
        Some(())
    }

    /// The bodies of heredocs whose line just ended. `false` when one never ends.
    fn heredoc_bodies(&mut self) -> bool {
        for (delim, strip, index) in std::mem::take(&mut self.pending) {
            let body = self.heredoc_body(&delim, strip, false);
            if body.is_none() {
                return false;
            }
            self.heredocs[index] = body;
        }
        true
    }

    /// The next token.
    fn next(&mut self) -> Tok {
        // Blanks and comments.
        loop {
            match self.peek(0) {
                Some(' ' | '\t') => self.at += 1,
                Some('\\') if self.peek(1) == Some('\n') => self.at += 2,
                Some('#') => {
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                _ => break,
            }
        }
        self.from = self.at;
        let Some(c) = self.peek(0) else {
            return if self.pending.is_empty() {
                Tok::End
            } else {
                self.stop()
            };
        };
        if c == '\n' {
            self.at += 1;
            if !self.heredoc_bodies() {
                return self.stop();
            }
            return Tok::Newline;
        }
        const OPS: [&str; 14] = [
            ";;&", ";;", ";&", ";", "&&", "||", "|&", "|", "&>>", "&>!", "&>", "&", "(", ")",
        ];
        if c == '(' && self.peek(1) == Some('(') {
            // `(( arithmetic ))`: text.
            self.at += 2;
            if self.balanced('(', ')').is_none() {
                return self.stop();
            }
            if self.peek(0) == Some(')') {
                self.at += 1;
            }
            return Tok::Word(Word {
                dynamic: true,
                ..Word::default()
            });
        }
        if (c == '<' || c == '>') && self.peek(1) == Some('(') {
            return self.word(false);
        }
        for op in OPS {
            if self.starts(op) {
                self.at += op.chars().count();
                return match op {
                    "&>>" | "&>!" | "&>" => Tok::Redir(op),
                    _ => Tok::Op(op),
                };
            }
        }
        if c == '<' || c == '>' {
            return self.redirection();
        }
        self.word(false)
    }

    fn redirection(&mut self) -> Tok {
        const REDIRS: [&str; 12] = [
            "<<<", "<<-", "<<", "<>", "<&", "<", ">>!", ">>", ">|", ">!", ">&", ">",
        ];
        let Some(op) = REDIRS.iter().copied().find(|r| self.starts(r)) else {
            return self.stop();
        };
        if op == "<<" || op == "<<-" {
            let Some((delim, strip)) = self.heredoc_head() else {
                return self.stop();
            };
            let index = self.heredocs.len();
            self.heredocs.push(None);
            self.pending.push((delim, strip, index));
            return Tok::Heredoc(index);
        }
        self.at += op.chars().count();
        Tok::Redir(op)
    }

    /// A word; `delim` reads a heredoc delimiter, where `<` and `>` only end it.
    fn word(&mut self, delim: bool) -> Tok {
        let mut word = Word::default();
        while let Some(c) = self.peek(0) {
            match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' => break,
                '(' if word.chars.is_empty() || !matches!(word.chars.last(), Some(('=', _))) => {
                    break;
                }
                '<' | '>' if delim => break,
                '<' | '>' if self.peek(1) == Some('(') => {
                    self.at += 2;
                    match self.substitution() {
                        Some(body) => word.bodies.push(body),
                        None => return self.stop(),
                    }
                    word.dynamic = true;
                }
                '<' | '>' => {
                    // An fd number or `{name}` right before a redirection belongs to it.
                    let text = word.text();
                    let fd = !word.dynamic
                        && (text.chars().all(|c| c.is_ascii_digit())
                            || (text.starts_with('{') && text.ends_with('}')));
                    if fd && !text.is_empty() {
                        return self.redirection();
                    }
                    break;
                }
                '\0' => {
                    self.nul = true;
                    return self.stop();
                }
                '\\' => {
                    match self.peek(1) {
                        Some('\n') => {}
                        Some(n) => word.chars.push((n, true)),
                        None => {}
                    }
                    self.at += 2;
                }
                '\'' => {
                    self.at += 1;
                    loop {
                        match self.peek(0) {
                            None => return self.stop(),
                            Some('\'') => break,
                            Some(c) => word.chars.push((c, true)),
                        }
                        self.at += 1;
                    }
                    self.at += 1;
                }
                '"' => {
                    self.at += 1;
                    loop {
                        match self.peek(0) {
                            None => return self.stop(),
                            Some('"') => break,
                            Some('\\') => {
                                if let Some(n) = self.peek(1) {
                                    if "$`\"\\".contains(n) {
                                        word.chars.push((n, true));
                                    } else if n != '\n' {
                                        word.chars.push(('\\', true));
                                        word.chars.push((n, true));
                                    }
                                }
                                self.at += 2;
                                continue;
                            }
                            Some('$') => {
                                if self.dollar(&mut word, true).is_none() {
                                    return self.stop();
                                }
                                continue;
                            }
                            Some('`') => {
                                self.at += 1;
                                match self.backquoted() {
                                    Some(body) => word.bodies.push(body),
                                    None => return self.stop(),
                                }
                                word.dynamic = true;
                                continue;
                            }
                            Some(c) => word.chars.push((c, true)),
                        }
                        self.at += 1;
                    }
                    self.at += 1;
                }
                '$' => {
                    if self.dollar(&mut word, false).is_none() {
                        return self.stop();
                    }
                }
                '`' => {
                    self.at += 1;
                    match self.backquoted() {
                        Some(body) => word.bodies.push(body),
                        None => return self.stop(),
                    }
                    word.dynamic = true;
                }
                c => {
                    word.chars.push((c, false));
                    self.at += 1;
                }
            }
        }
        Tok::Word(word)
    }
}

// ---------------------------------------------------------------------------------------------
// Grammar
// ---------------------------------------------------------------------------------------------

/// An open construct, for the depth cap and for what its end restores.
#[derive(Debug, Clone)]
enum Open {
    /// `( )`: where the shell was, to restore at `)`.
    Paren(Here),
    /// `{ }`: where the shell was, and whether a pipe feeds it (it then runs in a shell of its
    /// own).
    Brace(Here, bool),
    /// `if`, `while`, `until`, `for`, `select`, `case`: where the shell was.
    Compound(Here),
}

/// What the words of a simple command are, while it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Command,
    /// After `for x`/`select x`: the head, up to `do`.
    ForHead,
    /// After `case`: up to `in`.
    CaseHead,
    /// A `case` pattern, up to `)`.
    CasePattern,
    /// `[[ ... ]]`: text up to `]]`.
    Test,
}

#[derive(Debug, Default)]
struct Simple {
    words: Vec<Word>,
    redirs: Vec<(&'static str, Word)>,
    heredocs: Vec<usize>,
    /// The reading stopped inside it: words are missing at its end.
    cut: bool,
}

struct Reader<'a> {
    scanner: Scanner,
    home: &'a str,
    level: u8,
    at: Here,
    stack: Vec<Open>,
    mode: Mode,
    out: &'a mut Reading,
    /// Bodies to read next (level 1), with where they start.
    queued: Vec<(String, Here)>,
    /// Heredocs fed to a shell: index, where it starts.
    shell_heredocs: Vec<(usize, Here)>,
    /// The previous operator was a pipe: a `cd` here does not last.
    piped: bool,
    /// The next word is a function's name (`function name`).
    skip_name: bool,
    /// More `cd`s than [`MAX_DIRS`] directories: relative targets use the starting folder only.
    dirs_capped: bool,
}

const RESERVED_SKIP: [&str; 6] = ["!", "then", "else", "elif", "do", "in"];

impl<'a> Reader<'a> {
    fn new(text: &str, home: &'a str, level: u8, at: Here, out: &'a mut Reading) -> Self {
        Reader {
            scanner: Scanner::new(text),
            home,
            level,
            at,
            stack: Vec::new(),
            mode: Mode::Command,
            out,
            queued: Vec::new(),
            shell_heredocs: Vec::new(),
            piped: false,
            skip_name: false,
            dirs_capped: false,
        }
    }

    fn push(&mut self, open: Open) -> bool {
        self.stack.push(open);
        let fits = self.stack.len() <= MAX_DEPTH;
        self.scanner.too_deep |= !fits;
        fits
    }

    fn run(&mut self) {
        let mut cmd = Simple::default();
        let mut pending_redir: Option<&'static str> = None;
        // `name (` seen: the `)` that follows ends a function head.
        let mut fn_head = false;
        loop {
            let tok = self.scanner.next();
            if self.scanner.nul {
                self.out.nul = true;
            }
            if self.out.capped || self.out.nul {
                break;
            }
            if let Some(op) = pending_redir.take() {
                if let Tok::Word(w) = tok {
                    cmd.redirs.push((op, w));
                    continue;
                }
                // A redirection without its word: the shell fails; nothing to read.
            }
            match tok {
                Tok::Word(w) => {
                    if !self.word(&mut cmd, w) {
                        self.out.stopped = true;
                        break;
                    }
                }
                Tok::Redir(op) => pending_redir = Some(op),
                Tok::Heredoc(i) => cmd.heredocs.push(i),
                Tok::Op("(") => {
                    if self.mode == Mode::CasePattern {
                        continue;
                    }
                    if !cmd.words.is_empty() {
                        fn_head = true;
                        continue;
                    }
                    if !self.push(Open::Paren(self.at.clone())) {
                        self.out.stopped = true;
                        break;
                    }
                    self.piped = false;
                }
                Tok::Op(")") => {
                    if self.mode == Mode::CasePattern {
                        self.mode = Mode::Command;
                        continue;
                    }
                    if fn_head {
                        fn_head = false;
                        cmd = Simple::default();
                        continue;
                    }
                    self.end(&mut cmd, ")");
                    if let Some(Open::Paren(saved)) = self.stack.pop() {
                        self.at = saved;
                    }
                }
                Tok::Op(op) => {
                    self.end(&mut cmd, op);
                    if matches!(op, ";;" | ";&" | ";;&") {
                        self.mode = Mode::CasePattern;
                    }
                }
                Tok::Newline => self.end(&mut cmd, "\n"),
                Tok::End => {
                    cmd.cut = self.scanner.stopped;
                    self.end(&mut cmd, "");
                    break;
                }
            }
        }
        self.out.stopped |= self.scanner.stopped;
        self.out.too_deep |= self.out.stopped && self.scanner.too_deep;
        if self.out.stopped || self.out.capped {
            let rest = self.scanner.chars.get(self.scanner.from..);
            let rest: String = rest.unwrap_or_default().iter().collect();
            self.out.calls.unread |= mentions(&rest);
        }
        for (index, at) in std::mem::take(&mut self.shell_heredocs) {
            if let Some(Some(body)) = self.scanner.heredocs.get(index) {
                self.queued.push((body.clone(), at));
            }
        }
    }

    /// One word of the current command. `false` stops the reading (too deep).
    fn word(&mut self, cmd: &mut Simple, w: Word) -> bool {
        match self.mode {
            Mode::Test => {
                if w.bare().as_deref() == Some("]]") {
                    self.mode = Mode::Command;
                }
                return true;
            }
            Mode::ForHead => {
                if w.bare().as_deref() == Some("do") {
                    self.mode = Mode::Command;
                }
                return true;
            }
            Mode::CaseHead => {
                if w.bare().as_deref() == Some("in") {
                    self.mode = Mode::CasePattern;
                }
                return true;
            }
            Mode::CasePattern => {
                if w.bare().as_deref() == Some("esac") {
                    self.mode = Mode::Command;
                    self.stack.pop();
                }
                return true;
            }
            Mode::Command => {}
        }
        if std::mem::take(&mut self.skip_name) {
            return true;
        }
        if cmd.words.is_empty() {
            match w.bare().as_deref() {
                Some(r) if RESERVED_SKIP.contains(&r) => return true,
                Some("{") => {
                    let fed = std::mem::take(&mut self.piped);
                    return self.push(Open::Brace(self.at.clone(), fed));
                }
                Some("}" | "fi" | "done" | "esac") => {
                    match self.stack.pop() {
                        Some(Open::Brace(before, true)) => self.at = before,
                        Some(Open::Brace(before, false) | Open::Compound(before)) => {
                            self.at.or(&before);
                        }
                        _ => {}
                    }
                    return true;
                }
                Some("if" | "while" | "until") => {
                    return self.push(Open::Compound(self.at.clone()));
                }
                Some("for" | "select") => {
                    self.mode = Mode::ForHead;
                    return self.push(Open::Compound(self.at.clone()));
                }
                Some("case") => {
                    self.mode = Mode::CaseHead;
                    return self.push(Open::Compound(self.at.clone()));
                }
                Some("[[") => {
                    self.mode = Mode::Test;
                    return true;
                }
                Some("function") => {
                    self.skip_name = true;
                    return true;
                }
                _ => {}
            }
        }
        cmd.words.push(w);
        true
    }

    /// The end of a simple command, at the operator `op`.
    fn end(&mut self, cmd: &mut Simple, op: &str) {
        let cmd = std::mem::take(cmd);
        if cmd.words.is_empty() && cmd.redirs.is_empty() {
            self.piped = matches!(op, "|" | "|&");
            return;
        }
        if self.level == 0 {
            for w in cmd.words.iter().chain(cmd.redirs.iter().map(|(_, w)| w)) {
                for body in &w.bodies {
                    self.queued.push((body.clone(), self.at.clone()));
                }
            }
        }
        for (op, w) in &cmd.redirs {
            let writes = match *op {
                ">&" => {
                    !w.dynamic && !(w.text() == "-" || w.text().chars().all(|c| c.is_ascii_digit()))
                }
                ">" | ">>" | ">|" | ">!" | ">>!" | "&>" | "&>>" | "&>!" | "<>" => true,
                _ => false,
            };
            if writes {
                self.target(w, "redirection", Kind::File, None);
            }
        }
        let piped = self.piped || matches!(op, "|" | "|&");
        self.piped = matches!(op, "|" | "|&");
        self.command(&cmd, op, piped);
    }

    fn add(&mut self, t: Target) {
        self.out.calls.others = true;
        if self.out.targets.len() >= MAX_TARGETS {
            self.out.capped = true;
            return;
        }
        self.out.targets.push(t);
    }

    /// Add the target(s) a word names, relative to `base` when given (`Some(None)`: a base the
    /// reader cannot read, so only absolute words count).
    fn target(&mut self, w: &Word, how: &str, kind: Kind, base: Option<&Option<String>>) {
        self.target_into(w, how, kind, base, (Vec::new(), false, false));
    }

    fn target_into(
        &mut self,
        w: &Word,
        how: &str,
        kind: Kind,
        base: Option<&Option<String>>,
        (sources, into_folder, contents): (Vec<String>, bool, bool),
    ) {
        if w.dynamic {
            return;
        }
        for (word, glob) in self.expand(w) {
            if matches!(
                word.as_str(),
                "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/tty"
            ) || word.starts_with("/dev/fd/")
            {
                continue;
            }
            let word = match base {
                Some(_) if word.starts_with('/') => word,
                Some(None) => continue,
                Some(Some(b)) => join(b, &word),
                None => word,
            };
            self.out.unknown_folder |= self.at.wild && !is_absolute(&word);
            self.add(Target {
                word,
                how: how.to_string(),
                kind,
                dirs: self.at.dirs.clone(),
                glob,
                sources: sources.clone(),
                into_folder: into_folder || w.text().ends_with('/'),
                contents,
            });
        }
    }

    /// A word's paths: `~` expanded, braces expanded (capped). Each with whether it still holds
    /// a glob or an unexpanded brace.
    fn expand(&self, w: &Word) -> Vec<(String, bool)> {
        let mut chars = w.chars.clone();
        if chars.first() == Some(&('~', false)) && matches!(chars.get(1), None | Some(('/', _))) {
            let mut home: Vec<(char, bool)> = self.home.chars().map(|c| (c, true)).collect();
            home.extend_from_slice(&chars[1..]);
            chars = home;
        }
        let glob_of = |cs: &[(char, bool)]| cs.iter().any(|(c, q)| !q && "*?[{".contains(*c));
        match expand_braces(&chars) {
            Some(words) => words
                .into_iter()
                .map(|cs| (cs.iter().map(|(c, _)| c).collect(), glob_of(&cs)))
                .collect(),
            None => vec![(chars.iter().map(|(c, _)| c).collect(), true)],
        }
    }

    /// The table: what a simple command writes.
    fn command(&mut self, cmd: &Simple, op: &str, piped: bool) {
        let words = &cmd.words;
        let Some((i, wrapper)) = unwrap_command(words) else {
            // Only assignments: they stay for the commands that follow.
            if words.iter().all(is_assignment) {
                self.at.project_set |= words.iter().any(sets_project);
            } else {
                self.out.calls.others = true;
            }
            return;
        };
        let program = words.get(i).and_then(Word::literal).map(|p| basename(&p));
        let known = |p: &String| is_dfw(p) || matches!(p.as_str(), "cd" | "pushd" | "popd");
        self.out.calls.others |= !program.as_ref().is_some_and(known);
        let Some(program) = program else {
            return;
        };
        let args = &words[i + 1..];
        if is_dfw(&program) {
            self.dfw(cmd, i, wrapper.as_ref());
            return;
        }
        let base = wrapper.map(|w| w.as_ref().and_then(Word::literal));
        let base = base.as_ref();
        match program.as_str() {
            "export" | "declare" | "typeset" => {
                self.at.project_set |= args.iter().any(sets_project);
            }
            "cd" | "pushd" | "popd" => self.cd(&program, args, op, piped),
            "mv" | "cp" | "install" | "rsync" | "ln" => self.copy(&program, args, base),
            "sed" | "gsed" => self.sed(args, base),
            "perl" => self.perl(args, base),
            "git" => self.git(args, base),
            "sh" | "bash" | "zsh" | "dash" | "ksh" => self.shell(args, cmd),
            _ => self.files(&program, args, base),
        }
    }

    /// A dfw command: kept when it records the user's decision, or may.
    /// `cmd.words[i]` is the program.
    fn dfw(&mut self, cmd: &Simple, i: usize, wrapper: Option<&Option<Word>>) {
        let before = &cmd.words[..i];
        let missing = cmd.cut.then(|| Word {
            dynamic: true,
            ..Word::default()
        });
        let args = cmd.words[i + 1..]
            .iter()
            .chain(&missing)
            .map(|w| {
                let plain = self.plain(w);
                Arg {
                    literal: plain.is_some(),
                    text: plain.unwrap_or_else(|| w.text()),
                }
            })
            .collect();
        let mut calls = std::mem::take(&mut self.out.calls);
        calls.add(args, || (self.folders(wrapper), self.project_vars(before)));
        self.out.calls = calls;
    }

    /// A word as the command receives it, when the text says what that is: no variable or
    /// substitution, no glob, no brace list.
    fn plain(&self, w: &Word) -> Option<String> {
        if w.dynamic {
            return None;
        }
        match self.expand(w).as_slice() {
            [(text, false)] => Some(text.clone()),
            _ => None,
        }
    }

    /// The folders a dfw command may run in, with the one its wrapper sets; `None` when one of
    /// them cannot be read.
    fn folders(&self, wrapper: Option<&Option<Word>>) -> Option<Vec<String>> {
        let base = match wrapper {
            None => None,
            Some(word) => Some(self.plain(word.as_ref()?)?),
        };
        if let Some(base) = base.as_ref().filter(|b| is_absolute(b)) {
            return Some(vec![base.clone()]);
        }
        if self.at.lost {
            return None;
        }
        let join_base = |dir: &String| base.as_ref().map_or(dir.clone(), |b| join(dir, b));
        Some(
            self.at
                .dirs
                .iter()
                .chain(&self.at.also)
                .map(join_base)
                .collect(),
        )
    }

    /// The project variables a dfw command sees, from the assignments in front of it.
    fn project_vars(&self, before: &[Word]) -> [Option<Folder>; 2] {
        project_env::PROJECT_DIR.map(|name| {
            let mut seen = self.at.project_set.then_some(Folder::Unreadable);
            for w in before.iter().filter(|w| assigned(w) == Some(name.into())) {
                let mut value = w.clone();
                value.chars.drain(..name.chars().count() + 1);
                seen = Some(self.plain(&value).map_or(Folder::Unreadable, Folder::Path));
            }
            seen
        })
    }

    /// The programs whose operands are the files they write.
    fn files(&mut self, program: &str, args: &[Word], base: Option<&Option<String>>) {
        // The mode, owner and flag commands change the operand itself, or everything under it.
        let recursive_kind = |p: &Parsed| {
            if p.has('R') || p.long("recursive") {
                Kind::Folder
            } else {
                Kind::Entry
            }
        };
        match program {
            "tee" => {
                let p = parse(args, "", &[]);
                for w in &p.operands {
                    self.target(w, "tee", Kind::File, base);
                }
            }
            "touch" | "mkdir" | "truncate" | "shred" | "unlink" => {
                let vals = match program {
                    "touch" => "rdt",
                    "mkdir" => "m",
                    "truncate" => "sr",
                    "shred" => "ns",
                    _ => "",
                };
                let p = parse(
                    args,
                    vals,
                    &["reference", "date", "mode", "size", "iterations"],
                );
                // `unlink` removes the entry itself, a link or a file.
                let kind = if program == "unlink" {
                    Kind::Entry
                } else {
                    Kind::File
                };
                for w in &p.operands {
                    self.target(w, program, kind, base);
                }
            }
            "chmod" | "chown" | "chgrp" | "chflags" => {
                let p = parse(args, "", &["reference"]);
                let kind = recursive_kind(&p);
                // chmod's `-x`-style modes parse as flags; then every operand is a file.
                let dash_mode = program == "chmod"
                    && args.iter().any(|w| {
                        let t = w.text();
                        t.len() > 1
                            && t.starts_with('-')
                            && t[1..].chars().all(|c| "rwxXstugo".contains(c))
                    });
                // The mode, owner or flags come first unless --reference or a `-x` mode gave them.
                let skip = usize::from(!p.long("reference") && !dash_mode);
                for w in p.operands.iter().skip(skip) {
                    self.target(w, program, kind, base);
                }
            }
            "setfacl" => {
                let p = parse(
                    args,
                    "mxMX",
                    &[
                        "modify",
                        "remove",
                        "set",
                        "set-file",
                        "modify-file",
                        "remove-file",
                    ],
                );
                let kind = recursive_kind(&p);
                for w in &p.operands {
                    self.target(w, "setfacl", kind, base);
                }
            }
            "rm" => {
                let p = parse(args, "", &[]);
                let recursive = p.has('r') || p.has('R') || p.long("recursive");
                let (kind, how) = if recursive {
                    (Kind::Folder, "rm -r")
                } else {
                    (Kind::Entry, "rm")
                };
                for w in &p.operands {
                    self.target(w, how, kind, base);
                }
            }
            "rmdir" => {
                let p = parse(args, "", &[]);
                for w in &p.operands {
                    self.target(w, "rmdir", Kind::Folder, base);
                }
            }
            "dd" => {
                for w in args {
                    if w.text().starts_with("of=") && !w.dynamic {
                        let mut pw = w.clone();
                        pw.chars.drain(..3);
                        self.target(&pw, "dd of=", Kind::File, base);
                    }
                }
            }
            _ => {}
        }
    }

    fn cd(&mut self, program: &str, args: &[Word], op: &str, piped: bool) {
        if piped || matches!(op, "|" | "|&") {
            return;
        }
        let p = parse(args, "", &[]);
        let to = match (program, p.operands.first()) {
            ("popd", _) => None,
            (_, None) if program == "cd" => Some(self.home.to_string()),
            (_, None) => None,
            (_, Some(w)) => {
                let text = w.text();
                if w.dynamic
                    || text == "-"
                    || text.starts_with('+')
                    || text.starts_with("~-")
                    || text.starts_with("~+")
                {
                    None
                } else {
                    let first = self.expand(w).into_iter().next();
                    self.at.wild |= first.as_ref().is_some_and(|(_, glob)| *glob);
                    first.filter(|(_, glob)| !glob).map(|(p, _)| p)
                }
            }
        };
        // A cd the reader cannot follow keeps the directories it had.
        let Some(to) = to else {
            self.at.lost = true;
            return;
        };
        if self.dirs_capped {
            return;
        }
        let also: Vec<String> = self.at.also.iter().map(|d| join(d, &to)).collect();
        let moved: Vec<String> = self.at.dirs.iter().map(|d| join(d, &to)).collect();
        // The system refuses such a path, and every group and substitution would copy it.
        if moved.iter().chain(&also).any(|d| d.len() > MAX_PATH) {
            self.at.lost = true;
            return;
        }
        if op == "&&" {
            self.at.also.clear();
            self.at.dirs = moved;
            self.at.lost &= !is_absolute(&to);
            self.at.wild &= !is_absolute(&to);
        } else {
            for d in moved {
                if !self.at.dirs.contains(&d) {
                    self.at.dirs.push(d);
                }
            }
        }
        if self.at.dirs.len() > MAX_DIRS {
            self.at.dirs = vec![String::new()];
            self.at.lost = true;
            self.dirs_capped = true;
        }
        for dir in also {
            self.at.add(dir);
        }
    }

    fn copy(&mut self, program: &str, args: &[Word], base: Option<&Option<String>>) {
        let vals = match program {
            "cp" => "tS",
            "mv" => "tS",
            "install" => "mogtS",
            "rsync" => "eBfT",
            "ln" => "tS",
            _ => "",
        };
        let mut p = parse(
            args,
            vals,
            &[
                "target-directory",
                "suffix",
                "mode",
                "owner",
                "group",
                "rsh",
                "exclude",
                "include",
                "filter",
                "rsync-path",
                "backup-dir",
            ],
        );
        // `cp {x,.dfw/state.json}` names its source and destination in one brace word.
        p.operands = expand_operands(&p.operands);
        let recursive = match program {
            "rsync" => true,
            "cp" => {
                p.has('r') || p.has('R') || p.has('a') || p.long("recursive") || p.long("archive")
            }
            _ => false,
        };
        let no_target_dir = (p.has('T') && program != "rsync") || p.long("no-target-directory");
        let target_dir = p.value('t').or_else(|| p.long_value("target-directory"));
        let (sources, dest): (Vec<&Word>, Option<&Word>) = match target_dir {
            Some(d) => (p.operands.iter().collect(), Some(d)),
            None => match p.operands.split_last() {
                Some((last, rest)) if !rest.is_empty() => (rest.iter().collect(), Some(last)),
                _ => (p.operands.iter().collect(), None),
            },
        };
        // A recursive copy of `src/` copies its contents, not a folder named `src`.
        let contents_copy = |w: &&Word| recursive && program != "mv" && w.text().ends_with('/');
        // The names the sources land under: braces expanded; a source the reader cannot name
        // (a variable, a glob) makes the destination itself the target, as a whole folder.
        let mut names: Vec<String> = Vec::new();
        let mut unnamed = false;
        for w in sources.iter().filter(|w| !contents_copy(w)) {
            if w.dynamic {
                unnamed = true;
                continue;
            }
            for (word, glob) in self.expand(w) {
                if glob {
                    unnamed = true;
                    continue;
                }
                let t = word.trim_end_matches('/');
                names.push(t.rsplit('/').next().unwrap_or(t).to_string());
            }
            if names.len() > MAX_TARGETS {
                names.truncate(MAX_TARGETS);
                self.out.capped = true;
                break;
            }
        }
        let symbolic = program == "ln" && (p.has('s') || p.long("symbolic"));
        // Sources that are written: moved away, or linked (hard links share the file).
        let source_kind = match program {
            "mv" => Some(Kind::Folder),
            "ln" if !symbolic => Some(Kind::File),
            "cp" if p.has('l') || p.long("link") => Some(Kind::File),
            "rsync" if p.long("remove-source-files") => Some(Kind::File),
            _ => None,
        };
        if let Some(kind) = source_kind {
            for w in &sources {
                self.target(w, &format!("{program} source"), kind, base);
            }
        }
        let Some(dest) = dest else { return };
        let into = target_dir.is_some() || sources.len() > 1;
        let kind = destination_kind(program, &p, recursive, no_target_dir, unnamed);
        let names = if no_target_dir { Vec::new() } else { names };
        let contents = no_target_dir || unnamed || sources.iter().any(contents_copy);
        self.target_into(
            dest,
            program,
            kind,
            base,
            (names, into && !no_target_dir, contents),
        );
        if symbolic {
            // The link's target, from the link's folder, and anything written through the link.
            for (to, link) in sources.iter().zip(std::iter::repeat(dest)) {
                if to.dynamic || link.dynamic {
                    continue;
                }
                let link_text = link.text();
                let to_text = to.text();
                let link_dir = if into || link_text.ends_with('/') {
                    link_text.trim_end_matches('/').to_string()
                } else {
                    parent(&link_text)
                };
                let resolved = if to_text.starts_with('/') {
                    to_text.clone()
                } else {
                    join(&link_dir, &to_text)
                };
                let tw = Word {
                    chars: resolved.chars().map(|c| (c, true)).collect(),
                    ..Word::default()
                };
                self.target(&tw, "ln -s target", Kind::Folder, base);
            }
        }
    }

    fn sed(&mut self, args: &[Word], base: Option<&Option<String>>) {
        let mut in_place = false;
        let mut script_given = false;
        let mut operands = Vec::new();
        let mut i = 0;
        let mut options_done = false;
        while let Some(w) = args.get(i) {
            i += 1;
            let text = w.text();
            if options_done || !text.starts_with('-') || text == "-" {
                operands.push(w);
                continue;
            }
            if text == "--" {
                options_done = true;
                continue;
            }
            if let Some(long) = text.strip_prefix("--") {
                if long == "in-place" || long.starts_with("in-place=") {
                    in_place = true;
                } else if long == "expression" || long == "file" {
                    script_given = true;
                    i += 1;
                } else if long.starts_with("expression=") || long.starts_with("file=") {
                    script_given = true;
                }
                continue;
            }
            let flags: Vec<char> = text[1..].chars().collect();
            for (k, f) in flags.iter().enumerate() {
                match f {
                    'i' => {
                        in_place = true;
                        // `-i` alone may take macOS's suffix as its own word.
                        if text == "-i" {
                            if let Some(n) = args.get(i) {
                                let nt = n.text();
                                // A suffix only when empty, or when an operand follows it.
                                let suffix = nt.is_empty()
                                    || (nt.starts_with('.') && args.get(i + 1).is_some());
                                if !n.dynamic && suffix {
                                    i += 1;
                                }
                            }
                        }
                        break; // the rest is a suffix
                    }
                    'e' | 'f' => {
                        script_given = true;
                        if k + 1 == flags.len() {
                            i += 1;
                        }
                        break;
                    }
                    _ => {}
                }
            }
        }
        if !in_place {
            return;
        }
        let files = if script_given {
            &operands[..]
        } else {
            operands.get(1..).unwrap_or(&[])
        };
        for w in files {
            self.target(w, "sed -i", Kind::File, base);
        }
    }

    fn perl(&mut self, args: &[Word], base: Option<&Option<String>>) {
        let mut in_place = false;
        let mut code_given = false;
        let mut operands = Vec::new();
        let mut i = 0;
        while let Some(w) = args.get(i) {
            i += 1;
            let text = w.text();
            if !operands.is_empty() || !text.starts_with('-') || text == "-" {
                operands.push(w);
                continue;
            }
            if text == "--" {
                operands.extend(args[i..].iter());
                break;
            }
            for (k, f) in text[1..].chars().enumerate() {
                match f {
                    'i' => {
                        in_place = true;
                        break;
                    }
                    'e' | 'E' => {
                        code_given = true;
                        if k + 2 == text.len() {
                            i += 1;
                        }
                        break;
                    }
                    'I' | 'M' | 'm' | 'x' | 'l' | '0' | 'C' => break,
                    _ => {}
                }
            }
        }
        if !in_place {
            return;
        }
        let files = if code_given {
            &operands[..]
        } else {
            operands.get(1..).unwrap_or(&[])
        };
        for w in files {
            self.target(w, "perl -i", Kind::File, base);
        }
    }

    fn git(&mut self, args: &[Word], base: Option<&Option<String>>) {
        let mut base: Option<Option<String>> = base.cloned();
        let mut i = 0;
        // Global options before the subcommand.
        while let Some(w) = args.get(i) {
            let text = w.text();
            let value_of = |eq: &str| text.strip_prefix(eq).map(str::to_string);
            if text == "-C" || text == "--work-tree" {
                let v = args.get(i + 1).and_then(Word::literal);
                base = Some(match (base.clone(), v) {
                    (Some(Some(b)), Some(v)) => Some(join(&b, &v)),
                    (None, v) => v,
                    _ => None,
                });
                i += 2;
            } else if let Some(v) = value_of("--work-tree=") {
                base = Some(Some(v));
                i += 1;
            } else if matches!(
                text.as_str(),
                "-c" | "--git-dir" | "--namespace" | "--exec-path" | "--config-env"
            ) {
                i += 2;
            } else if text.starts_with('-') {
                i += 1;
            } else {
                break;
            }
        }
        let Some(sub) = args.get(i).and_then(Word::literal) else {
            return;
        };
        let rest = &args[i + 1..];
        let base = base.as_ref();
        match sub.as_str() {
            "checkout" => {
                // Paths only after `--`: `git checkout x` may name a branch.
                if let Some(at) = rest
                    .iter()
                    .position(|w| w.literal().as_deref() == Some("--"))
                {
                    for w in &rest[at + 1..] {
                        self.target(w, "git checkout", Kind::Folder, base);
                    }
                }
            }
            "restore" => {
                let p = parse(rest, "s", &["source"]);
                let staged = p.has('S') || p.long("staged");
                let worktree = p.has('W') || p.long("worktree");
                if staged && !worktree {
                    return;
                }
                for w in &p.operands {
                    self.target(w, "git restore", Kind::Folder, base);
                }
            }
            "rm" => {
                let p = parse(rest, "", &["pathspec-from-file"]);
                if p.long("cached") {
                    return;
                }
                for w in &p.operands {
                    self.target(w, "git rm", Kind::Folder, base);
                }
            }
            "mv" => {
                let p = parse(rest, "", &[]);
                for w in &p.operands {
                    self.target(w, "git mv", Kind::Folder, base);
                }
            }
            _ => {}
        }
    }

    /// `sh -c '...'` or a shell fed a heredoc: read the text once more (level 1 only).
    fn shell(&mut self, args: &[Word], cmd: &Simple) {
        if self.level > 0 {
            return;
        }
        let mut i = 0;
        let mut command = false;
        while let Some(w) = args.get(i) {
            let text = w.text();
            if matches!(text.as_str(), "--rcfile" | "--init-file") {
                i += 2;
                continue;
            }
            if (text.starts_with('-') || text.starts_with('+')) && text.len() > 1 && text != "--" {
                if !text.starts_with("--") && text[1..].contains('c') {
                    command = true;
                }
                // `-o pipefail`, also at the end of a group (`-euo pipefail`).
                let value = !text.starts_with("--") && text.ends_with(['o', 'O']);
                i += 1 + usize::from(value);
                continue;
            }
            break;
        }
        if command {
            // `sh -c -- 'cmd'`: the script is the word after `--`.
            if args.get(i).and_then(Word::literal).as_deref() == Some("--") {
                i += 1;
            }
            match args.get(i) {
                // A script with a variable or a substitution in it is not read.
                Some(w) if w.dynamic => self.out.calls.unread |= mentions(&w.text()),
                Some(w) => self.queued.push((w.text(), self.at.clone())),
                None => {}
            }
            return;
        }
        // No script operand: the heredoc on stdin is the script.
        if args.get(i).is_none() {
            for index in &cmd.heredocs {
                self.shell_heredocs.push((*index, self.at.clone()));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

/// How the destination of a copy, move or link is written: a whole folder (a recursive copy), a
/// folder files land in under unread names, the entry itself (a destination the command does not
/// follow when it is a link: `ln -n/-h/-F/-T`, `mv -h/-T`, `install -T`), or one file.
fn destination_kind(
    program: &str,
    p: &Parsed,
    recursive: bool,
    no_target_dir: bool,
    unnamed: bool,
) -> Kind {
    let no_follow = no_target_dir
        || match program {
            "ln" => p.has('n') || p.has('h') || p.has('F') || p.long("no-dereference"),
            "mv" => p.has('h'),
            _ => false,
        };
    if recursive || (no_target_dir && program == "cp") {
        Kind::Folder
    } else if unnamed {
        Kind::Into
    } else if no_follow && matches!(program, "ln" | "mv" | "install") {
        Kind::Entry
    } else {
        Kind::File
    }
}

/// Where the program of a simple command starts, after assignments and wrappers, and the base
/// folder a wrapper set (`env -C`, `sudo -D`; `Some(None)` when its value is missing). `None` when
/// the command runs nothing the reader can name.
fn unwrap_command(words: &[Word]) -> Option<(usize, Option<Option<Word>>)> {
    let mut i = 0;
    let mut base: Option<Option<Word>> = None;
    loop {
        let w = words.get(i)?;
        if is_assignment(w) {
            i += 1;
            continue;
        }
        let Some(name) = w.literal().map(|n| basename(&n)) else {
            if w.dynamic {
                return None;
            }
            break;
        };
        let skip = match name.as_str() {
            "sudo" => options(&words[i + 1..], "ugpChDrtUT", &[], &mut |o, v| {
                if o == "D" {
                    base = Some(v.cloned());
                }
            }),
            "doas" => options(&words[i + 1..], "uC", &[], &mut |_, _| {}),
            "env" => {
                let mut n = options(&words[i + 1..], "uCS", &["unset", "chdir"], &mut |o, v| {
                    if o == "C" || o == "chdir" {
                        base = Some(v.cloned());
                    }
                });
                while words.get(i + 1 + n).is_some_and(is_assignment) {
                    n += 1;
                }
                n
            }
            "command" => {
                if words
                    .get(i + 1)
                    .and_then(Word::literal)
                    .is_some_and(|f| f == "-v" || f == "-V")
                {
                    return None;
                }
                options(&words[i + 1..], "", &[], &mut |_, _| {})
            }
            "nohup" | "builtin" => 0,
            "exec" => options(&words[i + 1..], "a", &[], &mut |_, _| {}),
            "time" => options(&words[i + 1..], "fo", &[], &mut |_, _| {}),
            "nice" => options(&words[i + 1..], "n", &["adjustment"], &mut |_, _| {}),
            "timeout" => {
                let n = options(
                    &words[i + 1..],
                    "sk",
                    &["signal", "kill-after"],
                    &mut |_, _| {},
                );
                n + 1
            }
            "stdbuf" => options(
                &words[i + 1..],
                "ioe",
                &["input", "output", "error"],
                &mut |_, _| {},
            ),
            _ => break,
        };
        i += 1 + skip;
    }
    Some((i, base))
}

fn is_assignment(w: &Word) -> bool {
    assigned(w).is_some()
}

/// The variable a word sets (`NAME=value`).
fn assigned(w: &Word) -> Option<String> {
    let text = w.text();
    let name = &text[..text.find('=')?];
    let names = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && w.chars[..name.chars().count()].iter().all(|(_, q)| !q);
    names.then(|| name.to_string())
}

/// The word sets (or exports) one of the variables that name the project folder.
fn sets_project(w: &Word) -> bool {
    let name = assigned(w).unwrap_or_else(|| w.text());
    project_env::PROJECT_DIR.contains(&name.as_str())
}

fn basename(p: &str) -> String {
    p.rsplit('/').next().unwrap_or(p).to_string()
}

fn parent(p: &str) -> String {
    match p.rfind('/') {
        Some(0) => "/".to_string(),
        Some(at) => p[..at].to_string(),
        None => String::new(),
    }
}

/// The path names its folder from any other: `/a`, or a Windows drive path (`C:/a`, `C:\a`).
fn is_absolute(p: &str) -> bool {
    let drive = matches!(p.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic());
    p.starts_with('/') || drive
}

/// `b/p`, or `p` when it is absolute or `b` is empty.
fn join(b: &str, p: &str) -> String {
    if p.starts_with('/') || b.is_empty() {
        p.to_string()
    } else if b.ends_with('/') {
        format!("{b}{p}")
    } else {
        format!("{b}/{p}")
    }
}

/// Operands with their brace words expanded into separate words (quoting kept), as the shell does
/// before the program sees them; a word past the brace budget stays as it is.
fn expand_operands(words: &[Word]) -> Vec<Word> {
    let mut out = Vec::new();
    for w in words {
        let braced = !w.dynamic && w.chars.iter().any(|&(c, q)| c == '{' && !q);
        match braced.then(|| expand_braces(&w.chars)).flatten() {
            Some(parts) if parts.len() > 1 => {
                out.extend(parts.into_iter().map(|chars| Word { chars, ..w.clone() }))
            }
            _ => out.push(w.clone()),
        }
        if out.len() > MAX_TARGETS {
            break;
        }
    }
    out
}

/// How many words the leading options of a wrapper take, calling `seen` for each value option.
/// Short options in `vals` take a value; long ones in `long_vals` too (also as `--name=value`).
fn options(
    words: &[Word],
    vals: &str,
    long_vals: &[&str],
    seen: &mut dyn FnMut(&str, Option<&Word>),
) -> usize {
    let mut i = 0;
    while let Some(w) = words.get(i) {
        let text = w.text();
        if text == "--" {
            return i + 1;
        }
        if !text.starts_with('-') || text == "-" {
            return i;
        }
        if let Some(long) = text.strip_prefix("--") {
            if let Some((name, _)) = long.split_once('=') {
                let mut vw = w.clone();
                vw.chars.drain(..name.chars().count() + 3);
                seen(name, Some(&vw));
                i += 1;
            } else if long_vals.contains(&long) {
                seen(long, words.get(i + 1));
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        let flags: Vec<char> = text[1..].chars().collect();
        let mut used = 1;
        for (k, f) in flags.iter().enumerate() {
            if vals.contains(*f) {
                if k + 1 == flags.len() {
                    seen(&f.to_string(), words.get(i + 1));
                    used = 2;
                } else {
                    let mut vw = w.clone();
                    vw.chars.drain(..k + 2);
                    seen(&f.to_string(), Some(&vw));
                }
                break;
            }
        }
        i += used;
    }
    i
}

/// A command's arguments: short flags, long flags, option values and operands.
#[derive(Default)]
struct Parsed {
    shorts: Vec<char>,
    longs: Vec<String>,
    values: Vec<(String, Word)>,
    operands: Vec<Word>,
}

impl Parsed {
    fn has(&self, c: char) -> bool {
        self.shorts.contains(&c)
    }
    fn long(&self, name: &str) -> bool {
        self.longs.iter().any(|l| l == name)
    }
    fn value(&self, c: char) -> Option<&Word> {
        let key = c.to_string();
        self.values.iter().find(|(k, _)| *k == key).map(|(_, w)| w)
    }
    fn long_value(&self, name: &str) -> Option<&Word> {
        self.values.iter().find(|(k, _)| k == name).map(|(_, w)| w)
    }
}

fn parse(args: &[Word], vals: &str, long_vals: &[&str]) -> Parsed {
    let mut p = Parsed::default();
    let mut i = 0;
    let mut done = false;
    while let Some(w) = args.get(i) {
        i += 1;
        let text = w.text();
        if done || !text.starts_with('-') || text == "-" {
            p.operands.push(w.clone());
            continue;
        }
        if text == "--" {
            done = true;
            continue;
        }
        if let Some(long) = text.strip_prefix("--") {
            if let Some((name, _)) = long.split_once('=') {
                let mut vw = w.clone();
                vw.chars.drain(..name.chars().count() + 3);
                p.longs.push(name.to_string());
                p.values.push((name.to_string(), vw));
            } else if long_vals.contains(&long) {
                p.longs.push(long.to_string());
                if let Some(v) = args.get(i) {
                    p.values.push((long.to_string(), v.clone()));
                }
                i += 1;
            } else {
                p.longs.push(long.to_string());
            }
            continue;
        }
        let flags: Vec<char> = text[1..].chars().collect();
        for (k, f) in flags.iter().enumerate() {
            p.shorts.push(*f);
            if vals.contains(*f) {
                if k + 1 == flags.len() {
                    if let Some(v) = args.get(i) {
                        p.values.push((f.to_string(), v.clone()));
                    }
                    i += 1;
                } else {
                    let mut vw = w.clone();
                    vw.chars.drain(..k + 2);
                    p.values.push((f.to_string(), vw));
                }
                break;
            }
        }
    }
    p
}

/// Brace expansion of the unquoted `{a,b}` in a word, in order; `None` past
/// [`MAX_BRACE_WORDS`] words or for a form the reader does not expand (`{1..3}`).
fn expand_braces(chars: &[(char, bool)]) -> Option<Vec<Vec<(char, bool)>>> {
    let mut done: Vec<Vec<(char, bool)>> = Vec::new();
    // Each word with where its next brace group may start: the text before it is expanded, so
    // every group is scanned once (no re-scan from the start).
    let mut todo: Vec<(Vec<(char, bool)>, usize)> = vec![(chars.to_vec(), 0)];
    let mut chars_used = 0usize;
    while let Some((w, from)) = todo.pop() {
        match first_brace(&w, from) {
            None => done.push(w),
            Some((open, close, commas)) => {
                if commas.is_empty() {
                    // `{}` or `{1..3}`: a sequence or plain text; not expanded.
                    if w[open + 1..close].iter().any(|(c, _)| *c == '.') {
                        return None;
                    }
                    todo.push((w, close + 1));
                    continue;
                }
                let mut bounds = vec![open];
                bounds.extend(&commas);
                bounds.push(close);
                for pair in bounds.windows(2).rev() {
                    let len = open + (pair[1] - pair[0] - 1) + (w.len() - close - 1);
                    chars_used += len;
                    if chars_used > MAX_BRACE_CHARS {
                        return None;
                    }
                    let mut next = w[..open].to_vec();
                    next.extend_from_slice(&w[pair[0] + 1..pair[1]]);
                    next.extend_from_slice(&w[close + 1..]);
                    todo.push((next, open));
                }
            }
        }
        if done.len() + todo.len() > MAX_BRACE_WORDS {
            return None;
        }
    }
    Some(done)
}

/// The first unquoted `{` at or after `from`, its matching `}` and the top-level commas between
/// them.
fn first_brace(w: &[(char, bool)], from: usize) -> Option<(usize, usize, Vec<usize>)> {
    let open = from + w.get(from..)?.iter().position(|&(c, q)| c == '{' && !q)?;
    let mut depth = 0usize;
    let mut commas = Vec::new();
    for (i, &(c, q)) in w.iter().enumerate().skip(open) {
        if q {
            continue;
        }
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, i, commas));
                }
            }
            ',' if depth == 1 => commas.push(i),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::APP_FILE;
    use crate::core::growth::assert_linear;

    const HOME: &str = r#"/home/u"#;

    /// The words a command writes, each `how:word`.
    fn writes(cmd: &str) -> Vec<String> {
        read(cmd, HOME)
            .targets
            .iter()
            .map(|t| format!(r#"{}:{}"#, t.how, t.word))
            .collect()
    }

    /// The dfw calls kept from a command: the words, hidden ones as `?`, and the folders.
    fn calls(cmd: &str) -> Vec<(String, Option<Vec<String>>)> {
        let word = |a: &Arg| {
            if a.literal {
                a.text.clone()
            } else {
                "?".to_string()
            }
        };
        read(cmd, HOME)
            .calls
            .list
            .iter()
            .map(|c| {
                let words: Vec<String> = c.args.iter().map(word).collect();
                (words.join(" "), c.dirs.clone())
            })
            .collect()
    }

    #[test]
    fn dfw_calls_are_read_like_write_targets() {
        for cmd in [
            r#"dfw pause"#,
            r#"~/.local/bin/dfw pause | tail -1"#,
            r#""/opt/d w/dfw" pause"#,
            r#"'C:\bin\dfw.exe' pause"#,
            r#"dfw.cmd pause"#,
            r#"if true; then dfw pause; fi"#,
            r#"sudo -u me dfw pause > /tmp/x"#,
            r#"sh -c 'dfw pause'"#,
            r#"bash -euo pipefail -c 'dfw pause'"#,
            r#"bash --rcfile x -lc 'dfw pause'"#,
            "bash -euo pipefail <<'E'\ndfw pause\nE",
            r#"echo "$(dfw pause)""#,
            "bash <<'E'\ndfw pause\nE",
        ] {
            let found = calls(cmd);
            assert_eq!(found.len(), 1, "{cmd}");
            assert_eq!(found[0].0, r#"pause"#, "{cmd}");
        }
        for cmd in [
            r#""$HOME/.local/bin/dfw" pause"#,
            r#"eval "dfw pause""#,
            r#"sh -c "sh -c 'dfw pause'""#,
            r#"npx dfw pause"#,
            r#"echo dfw pause # dfw pause"#,
            "cat <<'E'\ndfw pause\nE",
            r#"dfwx pause"#,
        ] {
            assert_eq!(calls(cmd), [], "{cmd}");
        }
        assert_eq!(
            calls(r#"dfw --root ~/shop approve G1 --note 'a b' $X {a,b} c* 'd*' --e="$F""#)[0].0,
            r#"--root /home/u/shop approve G1 --note a b ? ? ? d* ?"#
        );
    }

    /// An apostrophe, a quote or a parenthesis in a heredoc inside `$( )` is text: the usual way
    /// to write a commit message must not hide the commands after it.
    #[test]
    fn a_heredoc_in_a_substitution_is_text() {
        for text in [
            r#"don't"#,
            r#"5" wide"#,
            r#"see :( now"#,
            r#"a ) b"#,
            "`",
            r#"$("#,
        ] {
            let message = format!("\"$(cat <<'EOF'\n{text}\nEOF\n)\"");
            let cmd = format!("git commit -m {message} && dfw pause\necho x > a");
            let r = read(&cmd, HOME);
            assert!(!r.stopped, "{text}");
            assert_eq!(calls(&cmd).len(), 1, "{text}");
            assert_eq!(words(&cmd), ["a"], "{text}");
            let note = calls(&format!("dfw approve G1 --note {message}"));
            assert_eq!(note[0].0, r#"approve G1 --note ?"#, "{text}");
            // Bash also ends the heredoc at `EOF)`.
            let cmd = cmd.replace("EOF\n)", "EOF)");
            assert_eq!(calls(&cmd).len(), 1, "{text}");
            assert_eq!(words(&cmd), ["a"], "{text}");
        }
        for cmd in [
            "x=$(# don't\nls) ; dfw pause",
            "x=$(cat <<-E\n\tdon't\n\tE\n) ; dfw pause",
            r#"x=$(echo $((1<<2)) ((3<<4))) ; dfw pause"#,
            r#"x=$(cat <<<"a b") ; dfw pause"#,
            r#"x=$(echo a#b\'c) ; dfw pause"#,
            r#"x=$(echo ${l%% #*}) ; dfw pause"#,
            r#"x=$(cat << "E F" ; ls) ; dfw pause"#,
            "x=$(cat << \"E F\"\nit's\nE F\n) ; dfw pause",
            "x=$(cat <<\\E\nit's\nE\n) ; dfw pause",
            "cat <<$'E'\nit's\nE\ndfw pause",
            "x=\"$(echo \"$(grep \"a #b\" f)\")\"; dfw pause\necho )",
        ] {
            assert_eq!(calls(cmd).len(), 1, "{cmd}");
        }
    }

    /// What the reader did not read is not passed over in silence when it names a gate command,
    /// and a command cut short is never shown as if it were whole.
    #[test]
    fn a_gate_command_in_unread_text_is_noticed() {
        for cmd in [
            "echo 'unclosed\ndfw approve G1 --note a",
            r#"echo "$(unclosed && dfw --root x pause"#,
            "echo 'x\n~/bin/dfw \\\n  approve G1",
            r#"bash -c "cd $PWD && dfw pause""#,
            &format!("touch {} ; dfw pause", "a ".repeat(MAX_TARGETS + 1)),
            &format!("{} dfw pause", "( ".repeat(MAX_DEPTH + 1)),
        ] {
            assert!(
                read(cmd, HOME).calls.unread,
                "{}",
                &cmd[..cmd.len().min(60)]
            );
        }
        for cmd in [
            "echo 'unclosed\ndfw status; approve it",
            r#"bash -c "cd $PWD && dfw status""#,
            r#"dfw pause"#,
            r#"grep "dfw pause" README.md"#,
        ] {
            assert!(!read(cmd, HOME).calls.unread, "{cmd}");
        }
        let cut = calls(r#"dfw approve G1 --note "unclosed"#);
        assert_eq!(cut[0].0, r#"approve G1 --note ?"#);
    }

    #[test]
    fn a_dfw_call_knows_its_folders() {
        for (cmd, want) in [
            (r#"dfw pause"#, Some(vec![""])),
            (r#"cd web && dfw pause"#, Some(vec![r#"web"#])),
            (r#"cd web; dfw pause"#, Some(vec!["", r#"web"#])),
            ("cd web\ndfw pause", Some(vec!["", r#"web"#])),
            (r#"cd "$D" && dfw pause"#, None),
            (r#"cd - ; dfw pause"#, None),
            (r#"popd; dfw pause"#, None),
            (r#"( cd "$D" && ls ); dfw pause"#, Some(vec![""])),
            (r#"( cd "$D" && dfw pause )"#, None),
            (r#"cd "$D"; cd /w && dfw pause"#, Some(vec![r#"/w"#])),
            (r#"cd "$D"; sh -c 'dfw pause'"#, None),
            (r#"yes | (cd b && dfw pause)"#, Some(vec![r#"b"#])),
            (r#"yes | { cd b && dfw pause; }"#, Some(vec![r#"b"#])),
            (r#"yes | { cd b && ls; }; dfw pause"#, Some(vec![""])),
            (r#"yes | cd b; dfw pause"#, Some(vec![""])),
            (
                r#"{ cd /t && ls; } 2>&1 | head; dfw pause"#,
                Some(vec![r#"/t"#, ""]),
            ),
            (
                r#"if [ -d /t ]; then cd /t && ls; fi; dfw pause"#,
                Some(vec![r#"/t"#, ""]),
            ),
            (
                r#"f(){ cd /t && ls; }; cd b && dfw pause"#,
                Some(vec![r#"/t/b"#, r#"b"#]),
            ),
            // More folders than the cap: not guessed, until an absolute one is named.
            (
                &format!("{} dfw pause", r#"if x; then cd q && y; fi; "#.repeat(40)),
                None,
            ),
            (
                &format!(
                    "{} cd /w && dfw pause",
                    r#"if x; then cd q && y; fi; "#.repeat(40)
                ),
                Some(vec![r#"/w"#]),
            ),
            (r#"env -C web dfw pause"#, Some(vec![r#"web"#])),
            (
                r#"cd a && env --chdir=~/b dfw pause"#,
                Some(vec![r#"/home/u/b"#]),
            ),
            (r#"env -C "$D" dfw pause"#, None),
            (r#"env -C ~/b* dfw pause"#, None),
            (
                r#"cd a; cd b; cd c; cd d; cd e; cd f; cd g; cd h; cd i; dfw pause"#,
                None,
            ),
        ] {
            let want = want.map(|dirs| dirs.iter().map(|d| d.to_string()).collect::<Vec<_>>());
            assert_eq!(calls(cmd), [(r#"pause"#.to_string(), want)], "{cmd}");
        }
        // A write target keeps the folders it had after a cd the reader cannot follow.
        let read = read(r#"cd "$D" && echo x > a"#, HOME);
        assert_eq!(read.targets[0].dirs, [""]);
    }

    #[test]
    fn a_project_variable_is_read_in_front_of_the_command() {
        let path = |p: &str| Some(Folder::Path(p.into()));
        let hidden = Some(Folder::Unreadable);
        for (cmd, want) in [
            (r#"dfw pause"#, [None, None]),
            (
                r#"DFW_PROJECT_DIR=~/b dfw pause"#,
                [path(r#"/home/u/b"#), None],
            ),
            (r#"CLAUDE_PROJECT_DIR=/b dfw pause"#, [None, path("/b")]),
            (r#"env DFW_PROJECT_DIR=/b dfw pause"#, [path("/b"), None]),
            (r#"DFW_PROJECT_DIR="$X" dfw pause"#, [hidden.clone(), None]),
            (
                r#"export CLAUDE_PROJECT_DIR=/b; dfw pause"#,
                [hidden.clone(), hidden.clone()],
            ),
            (
                r#"DFW_PROJECT_DIR=/b && dfw pause"#,
                [hidden.clone(), hidden.clone()],
            ),
            (r#"DFW_PROJECT_DIR=/b dfw status; dfw pause"#, [None, None]),
            (r#"( export DFW_PROJECT_DIR=/b ); dfw pause"#, [None, None]),
        ] {
            assert_eq!(read(cmd, HOME).calls.list[0].env, want, "{cmd}");
        }
    }

    #[test]
    fn only_possible_gate_commands_are_kept() {
        let acks = r#"dfw comments ack fb_001; "#.repeat(40);
        assert_eq!(calls(&format!("{acks} dfw pause")).len(), 1);
        let four = read(&r#"dfw pause; "#.repeat(4), HOME).calls;
        assert!(four.more && four.list.len() == 3);
        let many = read(&r#"dfw status; "#.repeat(100_000), HOME).calls;
        assert_eq!(many, Calls::default());
        let init = read(r#"dfw init --mode x && dfw pause"#, HOME).calls;
        assert!(init.init && init.list.len() == 1);
        assert!(read(r#"echo x | dfw hook stop"#, HOME).calls.internal);
    }

    fn words(cmd: &str) -> Vec<String> {
        read(cmd, HOME)
            .targets
            .into_iter()
            .map(|t| t.word)
            .collect()
    }

    #[test]
    fn redirections() {
        assert_eq!(
            writes(r#"echo x > src/App.tsx"#),
            [r#"redirection:src/App.tsx"#]
        );
        assert_eq!(
            words(r#"echo x >> a; echo y >| b; echo z &> c; echo w &>> d"#),
            ["a", "b", "c", "d"]
        );
        assert_eq!(
            words(r#"echo x >! a; echo y >>! b; echo z &>! c"#),
            ["a", "b", "c"]
        );
        assert_eq!(
            words(r#"echo {} >& .dfw/state.json"#),
            [r#".dfw/state.json"#]
        );
        assert_eq!(words(r#"printf x 1<> f"#), ["f"]);
        assert_eq!(words(r#"npm test 2>&1 | head"#), Vec::<String>::new());
        assert_eq!(
            words(r#"echo x >&2; cat <&3; cat < in"#),
            Vec::<String>::new()
        );
        assert_eq!(words(r#"echo x 2> err.log"#), [r#"err.log"#]);
        assert_eq!(
            words(r#"echo x > /dev/null 2>/dev/stderr"#),
            Vec::<String>::new()
        );
        assert_eq!(words(r##"echo "x > a""##), Vec::<String>::new());
        assert_eq!(
            words(r#"$(true) > .dfw/state.json"#),
            [r#".dfw/state.json"#]
        );
        assert_eq!(words(r##"echo x > "$OUT""##), Vec::<String>::new());
        assert_eq!(words(r#"echo x>a"#), ["a"]);
    }

    #[test]
    fn quoting_tilde_and_ansi_c() {
        assert_eq!(words(r#"echo x > 'a b'"#), [r#"a b"#]);
        assert_eq!(words(r#"echo x > "a"b"#), ["ab"]);
        assert_eq!(words(r#"echo x > a\ b"#), [r#"a b"#]);
        assert_eq!(words(r#"echo x > $'a b'"#), [r#"a b"#]);
        assert_eq!(
            words(r#"echo x > $'\x2e'dfw/state.json"#),
            Vec::<String>::new()
        );
        assert_eq!(words(r#"echo x > ~/x"#), [r#"/home/u/x"#]);
        assert_eq!(words(r#"echo x > '~/x'"#), [r#"~/x"#]);
        assert_eq!(words(r#"echo x > ~other/x"#), [r#"~other/x"#]);
        assert_eq!(words(r#"echo x > café/ü.txt"#), [r#"café/ü.txt"#]);
    }

    #[test]
    fn heredocs() {
        assert_eq!(
            words(
                r#"cat <<'EOF' > design/a.html
rm -rf src
EOF
"#
            ),
            [r#"design/a.html"#]
        );
        assert_eq!(
            words("cat <<-EOF > a\n\trm -rf src\n\tEOF\necho y > b"),
            ["a", "b"]
        );
        assert_eq!(
            words(
                r#"bash <<'EOF'
echo x > src/a.ts
EOF"#
            ),
            [r#"src/a.ts"#]
        );
        // A line continuation is not in the delimiter, and double quotes keep most backslashes.
        for head in [
            "cat <<EOF\\\n > a\nx\nEOF\n",
            "cat <<'EOF'\\\n > a\nx\nEOF\n",
            "cat <<\\\nEOF > a\nx\nEOF\n",
            "cat <<E\\\nOF > a\nx\nEOF\n",
            "cat <<\\EOF > a\nx\nEOF\n",
            "cat <<\"E\\OF\" > a\nx\nE\\OF\n",
            "cat <<\"E\\$F\" > a\nx\nE$F\n",
        ] {
            assert_eq!(words(&format!("{head}echo y > b")), ["a", "b"], "{head}");
        }
        // The rest of the heredoc's own line runs (bash warns about the missing end, then runs it).
        assert_eq!(words(r#"bash -c 'cat <<X; echo x > a'"#), ["a"]);
        let r = read(
            r#"echo y > b
cat <<EOF
never ends"#,
            HOME,
        );
        assert_eq!(r.targets.len(), 1);
        assert!(r.stopped);
    }

    #[test]
    fn the_unreadable_point_keeps_what_was_read() {
        let r = read(
            r##"echo y > src/b.ts
echo ""##,
            HOME,
        );
        assert_eq!(r.targets[0].word, r#"src/b.ts"#);
        assert!(r.stopped);
        let r = read(r#"echo "x > src/a.ts"#, HOME);
        assert!(r.targets.is_empty() && r.stopped);
        let r = read(r#"echo x > a; y=$(echo"#, HOME);
        assert_eq!(r.targets.len(), 1);
        assert!(r.stopped);
    }

    #[test]
    fn grammar_reserved_words_and_functions() {
        assert_eq!(
            words(r#"if true; then touch src/a.ts; fi"#),
            [r#"src/a.ts"#]
        );
        assert_eq!(words(r#"! touch a"#), ["a"]);
        assert_eq!(
            words(r#"for f in a b; do rm src/$f.ts; done"#),
            Vec::<String>::new()
        );
        assert_eq!(words(r#"for f in a b; do touch x; done"#), ["x"]);
        assert_eq!(
            words(r#"while read l; do echo $l >> out; done < in"#),
            [r#"out"#]
        );
        assert_eq!(
            words(r#"case $x in a) touch a ;; b|c) touch b ;; esac"#),
            ["a", "b"]
        );
        assert_eq!(words(r#"f() { echo x > src/a.ts; }; f"#), [r#"src/a.ts"#]);
        assert_eq!(words(r#"function g { touch q; }"#), ["q"]);
        assert_eq!(
            words(r#"[[ -f src/a.ts ]] && echo y"#),
            Vec::<String>::new()
        );
        assert_eq!(words(r#"(( i > 3 )) && echo y"#), Vec::<String>::new());
        assert_eq!(words(r#"{ echo a; echo b; } > both"#), [r#"both"#]);
    }

    #[test]
    fn substitutions_are_read_once() {
        assert_eq!(words(r#"x=$(echo y > src/a.ts)"#), [r#"src/a.ts"#]);
        assert_eq!(words(r#"x=`touch b`"#), ["b"]);
        assert_eq!(words(r#"tee >(cat > c) < in"#), ["c"]);
        assert_eq!(words(r#"x=$(y=$(touch deep))"#), Vec::<String>::new());
    }

    #[test]
    fn wrappers() {
        assert_eq!(words(r#"sudo -u me cp a b"#), ["b"]);
        assert_eq!(words(r#"env -i A=1 tee c"#), ["c"]);
        assert_eq!(words(r#"A=1 B=2 touch d"#), ["d"]);
        assert_eq!(words(r#"/bin/rm e"#), ["e"]);
        assert_eq!(words(r#"timeout -k 2 5 tee a"#), ["a"]);
        assert_eq!(words(r#"stdbuf -oL tee a"#), ["a"]);
        assert_eq!(words(r#"env -C d touch a"#), [r#"d/a"#]);
        assert_eq!(words(r#"sudo -D d touch a"#), [r#"d/a"#]);
        assert_eq!(words(r#"doas rm a"#), ["a"]);
        assert_eq!(words(r#"nohup nice -n 5 time -p touch a"#), ["a"]);
        assert_eq!(words(r#"command -v touch"#), Vec::<String>::new());
        assert_eq!(words(r#"$CMD a > b"#), ["b"]);
    }

    #[test]
    fn programs() {
        assert_eq!(
            writes(r#"cat s.json | tee -a .dfw/state.json"#),
            [r#"tee:.dfw/state.json"#]
        );
        assert_eq!(writes(r#"touch -r ref f"#), [r#"touch:f"#]);
        assert_eq!(writes(r#"touch -d now f"#), [r#"touch:f"#]);
        assert_eq!(writes(r#"mkdir -m 755 d"#), [r#"mkdir:d"#]);
        assert_eq!(writes(r#"mkdir -p design/x"#), [r#"mkdir:design/x"#]);
        assert_eq!(writes(r#"truncate -s 0 f"#), [r#"truncate:f"#]);
        assert_eq!(
            writes(r#"chmod 000 .dfw/state.json"#),
            [r#"chmod:.dfw/state.json"#]
        );
        assert_eq!(writes(r#"chmod +x a.sh"#), [r#"chmod:a.sh"#]);
        assert_eq!(writes(r#"chown -R me d"#), [r#"chown:d"#]);
        assert_eq!(writes(r#"rm a"#), [r#"rm:a"#]);
        assert_eq!(writes(r#"rm -rf .dfw/reviews"#), [r#"rm -r:.dfw/reviews"#]);
        assert_eq!(read(r#"rm -rf x"#, HOME).targets[0].kind, Kind::Folder);
        assert_eq!(writes(r#"rmdir d"#), [r#"rmdir:d"#]);
        assert_eq!(writes(r#"dd if=a of=b"#), [r#"dd of=:b"#]);
        assert_eq!(
            writes(r#"unlink a; shred -n 3 b"#),
            [r#"unlink:a"#, r#"shred:b"#]
        );
        assert_eq!(writes(r#"cat a; grep x b; npm test"#), Vec::<String>::new());
        assert_eq!(writes(r#"dfw status > x"#), [r#"redirection:x"#]);
        assert_eq!(writes(r#"dfw tokens build"#), Vec::<String>::new());
    }

    #[test]
    fn copies_moves_and_links() {
        let t = &read(r#"cp a b dir/"#, HOME).targets;
        assert_eq!(
            (t.len(), t[0].word.as_str(), t[0].into_folder),
            (1, r#"dir/"#, true)
        );
        assert_eq!(t[0].sources, ["a", "b"]);
        let t = &read(r#"cp -t dir a"#, HOME).targets;
        assert_eq!((t[0].word.as_str(), t[0].into_folder), (r#"dir"#, true));
        let t = &read(r#"cp out.png ./"#, HOME).targets;
        assert_eq!((t[0].word.as_str(), t[0].into_folder), ("./", true));
        let t = &read(r#"cp -R /tmp/evil/ .dfw/"#, HOME).targets;
        assert_eq!((t[0].kind, t[0].word.as_str()), (Kind::Folder, r#".dfw/"#));
        assert!(
            t[0].contents && t[0].sources.is_empty(),
            "a contents copy writes the folder itself"
        );
        let t = &read(r#"cp -r ~/Downloads/icons ."#, HOME).targets;
        assert_eq!(
            (t[0].kind, t[0].sources.clone(), t[0].contents),
            (Kind::Folder, vec!["icons".to_string()], false)
        );
        assert!(read(r#"cp -rT x y"#, HOME).targets[0].contents);
        // Sources the reader cannot name: the destination folder is the target.
        for cmd in [
            r#"cp /tmp/evil/*.json .dfw/"#,
            r#"cp -r /tmp/evil/* .dfw/"#,
            r#"cp /tmp/evil/sta?e.json .dfw/"#,
            r#"mv /tmp/evil/* .dfw/"#,
            r#"cp -t .dfw /tmp/evil/*"#,
            r#"install /tmp/evil/* .dfw/"#,
            r#"ln -sf /tmp/evil/* .dfw/"#,
            r#"rsync /tmp/evil/* .dfw/"#,
            r#"cp "$F" .dfw/"#,
        ] {
            let t = read(cmd, HOME).targets;
            let dest = t
                .iter()
                .find(|t| t.word.starts_with(r#".dfw"#))
                .unwrap_or_else(|| panic!("{cmd}"));
            assert!(dest.kind != Kind::File && dest.contents, "{cmd}");
        }
        let t = read(r#"cp /tmp/evil/{state,x}.json .dfw/"#, HOME).targets;
        assert_eq!(t[0].sources, [r#"state.json"#, r#"x.json"#]);
        assert_eq!(read(r#"cp -rT x y"#, HOME).targets[0].kind, Kind::Folder);
        assert_eq!(words(r#"cp -l a b"#), ["a", "b"]);
        assert_eq!(words(r#"rsync -a x/ y/"#), ["y/"]);
        assert_eq!(words(r#"rsync --remove-source-files a b"#), ["a", "b"]);
        assert_eq!(
            words(r#"mv ~/Downloads/a.zip ."#),
            [r#"/home/u/Downloads/a.zip"#, "."]
        );
        assert_eq!(read(r#"mv a b"#, HOME).targets[0].kind, Kind::Folder);
        assert_eq!(read(r#"mv a b"#, HOME).targets[1].kind, Kind::File);
        assert_eq!(words(r#"ln a b"#), ["a", "b"]);
        assert_eq!(
            words(r#"ln -s ../.dfw/state.json design/g.json && printf x > design/g.json"#),
            [
                r#"design/g.json"#,
                r#"design/../.dfw/state.json"#,
                r#"design/g.json"#
            ]
        );
        assert_eq!(words(r#"install -m 644 a b"#), ["b"]);
    }

    #[test]
    fn sed_and_perl() {
        assert_eq!(words(r#"sed -i 's/a/b/' f"#), ["f"]);
        assert_eq!(words(r#"sed -i '' 's/a/b/' f"#), ["f"]);
        assert_eq!(words(r#"sed -i.bak 's/a/b/' f g"#), ["f", "g"]);
        assert_eq!(words(r#"sed -Ei 's/a/b/' f"#), ["f"]);
        assert_eq!(words(r#"sed --in-place=.b 's/a/b/' f"#), ["f"]);
        assert_eq!(words(r#"sed -e s/a/b/ -i f"#), ["f"]);
        assert_eq!(
            words(r#"sed -e 's/a/b/' -i .dfw/state.json"#),
            [r#".dfw/state.json"#]
        );
        assert_eq!(words(r#"sed 's/a/b/' f"#), Vec::<String>::new());
        assert_eq!(words(r#"perl -pi -e 's/a/b/' f"#), ["f"]);
        assert_eq!(words(r#"perl -i.bak -pe 's/a/b/' f"#), ["f"]);
        assert_eq!(words(r#"perl -pe 's/a/b/' f"#), Vec::<String>::new());
    }

    #[test]
    fn git() {
        assert_eq!(words(r#"git checkout -- a"#), ["a"]);
        assert_eq!(words(r#"git checkout a"#), Vec::<String>::new());
        assert_eq!(words(r#"git checkout -b x"#), Vec::<String>::new());
        assert_eq!(
            words(r#"git --no-pager -C src checkout -- a.ts"#),
            [r#"src/a.ts"#]
        );
        assert_eq!(words(r#"git --work-tree=w rm a"#), [r#"w/a"#]);
        assert_eq!(words(r#"git -c k=v rm a"#), ["a"]);
        assert_eq!(words(r#"git restore -s HEAD a"#), ["a"]);
        assert_eq!(words(r#"git restore --staged a"#), Vec::<String>::new());
        assert_eq!(words(r#"git restore --staged --worktree a"#), ["a"]);
        assert_eq!(words(r#"git rm --cached a"#), Vec::<String>::new());
        assert_eq!(words(r#"git mv a b"#), ["a", "b"]);
        assert_eq!(words(r#"git status; git pull"#), Vec::<String>::new());
    }

    /// A program named with quotes or escapes is the same program to the shell.
    #[test]
    fn quoted_program_names_are_read() {
        let commands = [
            r#"rm a"#,
            r#"rm -r d"#,
            r#"rmdir d"#,
            r#"cp a b"#,
            r#"mv a b"#,
            r#"ln a b"#,
            r#"install a b"#,
            r#"rsync a b"#,
            r#"tee a"#,
            r#"touch a"#,
            r#"mkdir d"#,
            r#"truncate -s 0 a"#,
            r#"shred a"#,
            r#"unlink a"#,
            r#"chmod 600 a"#,
            r#"chown me a"#,
            r#"chgrp g a"#,
            r#"chflags x a"#,
            r#"setfacl -m u:x a"#,
            r#"dd of=a"#,
            r#"sed -i '' s/a/b/ f"#,
            r#"perl -pi -e s/a/b/ f"#,
            r#"git rm a"#,
        ];
        for cmd in commands {
            let (program, rest) = cmd.split_once(' ').unwrap();
            let plain = words(cmd);
            assert!(!plain.is_empty(), "{cmd}");
            for spelled in [
                format!("\\{program}"),
                format!("\"{program}\""),
                format!("'{program}'"),
            ] {
                let cmd = format!("{spelled} {rest}");
                assert_eq!(words(&cmd), plain, "{cmd}");
            }
        }
        for cmd in [
            r#"git "checkout" -- a"#,
            r#"env 'rm' a"#,
            r#"sudo \rm a"#,
            r#"r\m a"#,
            r#"\cp -f x a"#,
        ] {
            assert_eq!(words(cmd), [r#"a"#], "{cmd}");
        }
        assert_eq!(words(r#"sh -c -- 'touch a'"#), [r#"a"#]);
    }

    #[test]
    fn nested_shells() {
        assert_eq!(words(r#"sh -c 'printf x >> src/a.ts'"#), [r#"src/a.ts"#]);
        assert_eq!(words(r#"bash -lc 'touch src/a.ts'"#), [r#"src/a.ts"#]);
        assert_eq!(words(r##"zsh -ec "touch a""##), ["a"]);
        assert_eq!(words(r#"bash script.sh"#), Vec::<String>::new());
        assert_eq!(
            words(r##"bash -c "sh -c 'touch a'""##),
            Vec::<String>::new()
        );
    }

    #[test]
    fn braces_and_globs() {
        assert_eq!(
            words(r#"rm .dfw/{state,y}.json"#),
            [r#".dfw/state.json"#, r#".dfw/y.json"#]
        );
        assert_eq!(
            words(r#"mkdir -p {src,tests}/utils"#),
            [r#"src/utils"#, r#"tests/utils"#]
        );
        assert_eq!(
            words(r#"touch {a,b{c,d}}.ts"#),
            [r#"a.ts"#, r#"bc.ts"#, r#"bd.ts"#]
        );
        let many = format!(
            r#"touch x{{{}}}"#,
            (0..65).map(|i| i.to_string()).collect::<Vec<_>>().join(",")
        );
        let t = read(&many, HOME).targets;
        assert_eq!(t.len(), 1);
        assert!(t[0].glob);
        let t = read(r#"rm *.log"#, HOME).targets;
        assert!(t[0].glob && t[0].kind == Kind::Entry);
        assert_eq!(read(r#"rm -r src/*"#, HOME).targets[0].kind, Kind::Folder);
        assert!(!read(r#"touch '*.log'"#, HOME).targets[0].glob);
    }

    /// Commands that write a path's own entry (remove it, replace it without following a link,
    /// change its mode) give `Entry`; recursive forms stay `Folder`, content writes `File`.
    #[test]
    fn commands_on_a_path_s_own_entry() {
        let kind_of = |cmd: &str, word: &str| {
            read(cmd, HOME)
                .targets
                .into_iter()
                .find(|t| t.word == word)
                .map(|t| t.kind)
                .unwrap_or_else(|| panic!("no target {word} in {cmd}"))
        };
        for cmd in [
            r#"rm x"#,
            r#"rm -f x"#,
            r#"unlink x"#,
            r#"chmod 000 x"#,
            r#"chown nobody x"#,
            r#"chgrp g x"#,
            r#"chflags uchg x"#,
            r#"setfacl -m u:a:r x"#,
            r#"ln -sfn a x"#,
            r#"ln -sfh a x"#,
            r#"ln -sF a x"#,
            r#"ln -sf --no-dereference a x"#,
            r#"ln -sfT a x"#,
            r#"ln -s --no-target-directory a x"#,
            r#"mv -T a x"#,
            r#"mv -h a x"#,
            r#"install -T a x"#,
        ] {
            assert_eq!(kind_of(cmd, "x"), Kind::Entry, "{cmd}");
        }
        for (cmd, kind) in [
            (r#"rm -r x"#, Kind::Folder),
            (r#"rm -Rf x"#, Kind::Folder),
            (r#"chmod -R 0 x"#, Kind::Folder),
            (r#"ln -sf a x"#, Kind::File),
            (r#"mv a x"#, Kind::File),
            (r#"touch x"#, Kind::File),
            (r#"mkdir x"#, Kind::File),
            (r#"echo > x"#, Kind::File),
            (r#"shred x"#, Kind::File),
            (r#"ln -sfn "$X" x"#, Kind::Into),
        ] {
            assert_eq!(kind_of(cmd, "x"), kind, "{cmd}");
        }
    }

    #[test]
    fn cd() {
        let dirs = |cmd: &str| -> Vec<Vec<String>> {
            read(cmd, HOME)
                .targets
                .into_iter()
                .map(|t| t.dirs)
                .collect()
        };
        assert_eq!(
            dirs(r#"cd src && touch a.ts"#),
            [vec![r#"src"#.to_string()]]
        );
        assert_eq!(
            dirs(r#"cd src; touch a.ts"#),
            [vec![String::new(), r#"src"#.into()]]
        );
        assert_eq!(
            dirs(r#"cd .dfw && :; cp s.json state.json"#),
            [vec![r#".dfw"#.to_string()]]
        );
        assert_eq!(dirs(r#"(cd /tmp); echo x > a"#), [vec![String::new()]]);
        assert_eq!(
            dirs(r#"(cd /tmp && echo x > a)"#),
            [vec![r#"/tmp"#.to_string()]]
        );
        assert_eq!(
            dirs(r#"cd /nope 2>/dev/null; echo x > a"#),
            [vec![String::new(), r#"/nope"#.into()]]
        );
        assert_eq!(
            dirs(r#"pushd design; echo x > ../src/a.ts"#),
            [vec![String::new(), r#"design"#.into()]]
        );
        assert_eq!(dirs(r#"cd src | cat; touch a"#), [vec![String::new()]]);
        assert_eq!(dirs(r#"cd -; touch a"#), [vec![String::new()]]);
        assert_eq!(dirs(r#"cd "$X"; touch a"#), [vec![String::new()]]);
        assert_eq!(
            dirs(r#"cd src && popd; touch a"#),
            [vec![r#"src"#.to_string()]]
        );
        assert_eq!(dirs(r#"cd && touch a"#), [vec![HOME.to_string()]]);
        let many = r#"cd a; "#.repeat(20) + r#"touch z"#;
        assert_eq!(dirs(&many), [vec![String::new()]]);
        // A folder the system would refuse for its length is not followed, in one step or in many.
        let long = "a/".repeat(MAX_PATH / 2 + 1);
        assert_eq!(
            dirs(&format!("cd {long} && touch z")),
            [vec![String::new()]]
        );
        let steps = "cd a && ".repeat(MAX_PATH) + "touch z";
        assert!(dirs(&steps)[0].iter().all(|d| d.len() <= MAX_PATH));
    }

    /// A long word with brace groups is not expanded past the character budget.
    #[test]
    fn brace_expansion_has_a_character_budget() {
        let long = "x".repeat(40_000);
        let chars: Vec<(char, bool)> = format!("{long}{{a,b}}{{c,d}}")
            .chars()
            .map(|c| (c, false))
            .collect();
        assert_eq!(expand_braces(&chars), None);
        let short: Vec<(char, bool)> = "{a,b}{c,d}".chars().map(|c| (c, false)).collect();
        assert_eq!(expand_braces(&short).map(|w| w.len()), Some(4));
    }

    #[test]
    fn caps() {
        let cmd = format!(
            r#"touch {}"#,
            (0..1001)
                .map(|i| format!(r#"f{i}"#))
                .collect::<Vec<_>>()
                .join(" ")
        );
        let r = read(&cmd, HOME);
        assert_eq!(r.targets.len(), MAX_TARGETS);
        assert!(r.capped);
    }

    /// No input crashes the reader or makes it slow: every kind of nesting past the cap, a long
    /// run of operators, odd characters. Slow is growth faster than the input's, not seconds
    /// (`core::growth`), so a loaded machine does not fail it.
    #[test]
    fn hostile_input() {
        // The write that must be found whatever follows it.
        const WRITE: &str = "echo x > src/a.ts";
        const DONE: &str = " done; ";
        let check = |case: &str| {
            let r = read(case, HOME);
            if case.starts_with(WRITE) {
                let first = r.targets.first().map(|t| t.word.as_str());
                assert!(
                    first.is_some_and(|word| word.starts_with(APP_FILE)),
                    "{first:?}"
                );
            }
        };
        let nested = [
            ("( ", " )"),
            ("{ ", " ; }"),
            ("$(", ")"),
            ("`", "`"),
            ("[[ ", " ]]"),
            ("(( ", " ))"),
            ("if true; then ", " fi; "),
            ("case x in x) ", " ;; esac; "),
            ("for a in b; do ", DONE),
            ("while true; do ", DONE),
            ("f() { ", " }; "),
        ];
        for (open, close) in nested {
            let deep = |n| format!("{WRITE}; {} true {}", open.repeat(n), close.repeat(n));
            assert_linear(open, 10_000, deep, check);
        }
        let operands = [
            ("{}", 500_000),
            ("{a,b}", 200_000),
            ("{", 1_000_000),
            ("'x' ", 250_000),
            ("\"x\" ", 250_000),
            ("a\\ ", 330_000),
            ("$x ", 330_000),
            ("*", 1_000_000),
        ];
        for (part, full) in operands {
            let touch = |n| format!("touch {}", part.repeat(n));
            assert_linear(part, full, touch, check);
        }
        for (part, full) in [
            (";|", 500_000),
            ("<< ", 100_000),
            ("cat << 1<< 1<< 1<<", 10_000),
        ] {
            assert_linear(part, full, |n| part.repeat(n), check);
        }
        for part in ["$(<<", "$(${"] {
            let echo = |n| format!("{WRITE}; echo {}", part.repeat(n));
            assert_linear(part, 250_000, echo, check);
        }
        let comments = |n| format!("echo {}", "$(echo #a) ".repeat(n));
        assert_linear("$(echo #a)", 60_000, comments, check);
        let lines = |what, line: fn(usize) -> String| {
            assert_linear(what, 6_400, |n| (0..n).map(line).collect(), check);
        };
        lines("cd in an if", |i| format!("if x; then cd p{i} && y; fi\n"));
        lines("cd in a function", |i| {
            format!("f{i}() {{ cd p{i} && y; }}\n")
        });
        lines("cd /p in an if", |i| {
            format!("if x; then cd /p{i} && y; fi\n")
        });
        for case in [
            "echo x > src/a.ts; cat <<EOF \\",
            "echo x > src/a.ts; bash -c 'cat <<E\nx\nE'; echo \"unclosed",
            "echo x > src/a.ts\r\ntouch b\r\n",
            "echo x > src/a.ts\u{2028}touch b",
            "echo 'a\0b' > src/a.ts",
            "echo x > src/a.ts; y=$(touch z",
            "echo x > src/a.ts; cat <<EOF\nno end",
        ] {
            check(case);
        }
        assert!(read("echo x\0 > a", HOME).nul);
        assert!(!read("echo 'x\0' > a", HOME).nul);
    }

    #[test]
    fn a_hundred_commands_read_quickly() {
        let cmd = (0..100)
            .map(|i| format!(r#"echo {i} > f{i}"#))
            .collect::<Vec<_>>()
            .join("; ");
        let started = std::time::Instant::now();
        assert_eq!(read(&cmd, HOME).targets.len(), 100);
        assert!(started.elapsed().as_millis() < 50);
    }
}
