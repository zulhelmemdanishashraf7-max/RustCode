#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui::{self, Color32, Key, Modifiers, RichText};
use egui_extras::syntax_highlighting::{highlight, CodeTheme};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{channel, Receiver, Sender},
};

const BG: Color32 = Color32::from_rgb(18, 19, 20);
const SIDE: Color32 = Color32::from_rgb(25, 26, 27);
const ACCENT: Color32 = Color32::from_rgb(0, 122, 204);

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "RustCode",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default()),
            ..Default::default()
        },
        Box::new(|cc| Box::new(App::new(cc))),
    )
}

struct Tab {
    path: PathBuf,
    text: String,
    saved: String,
    crlf: bool,
}

impl Tab {
    fn dirty(&self) -> bool {
        self.text != self.saved
    }
    fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

// menu name -> (command, shortcut); "-" draws a separator
const MENUS: &[(&str, &[(&str, &str)])] = &[
    ("File", &[("New File", "Ctrl+N"), ("Open File", "Ctrl+O"), ("Open Folder", ""), ("-", ""), ("Save", "Ctrl+S"), ("Save As", ""), ("Save All", ""), ("-", ""), ("Auto Save", ""), ("Revert File", ""), ("Close Editor", "Ctrl+W"), ("Close Folder", ""), ("-", ""), ("Exit", "")]),
    ("Edit", &[("Undo", "Ctrl+Z"), ("Redo", "Ctrl+Y"), ("-", ""), ("Cut", "Ctrl+X"), ("Copy", "Ctrl+C"), ("Paste", "Ctrl+V"), ("-", ""), ("Find", "Ctrl+F"), ("Replace", "Ctrl+H"), ("-", ""), ("Find in Files", "Ctrl+Shift+F"), ("Toggle Line Comment", "Ctrl+/"), ("Toggle Block Comment", "Shift+Alt+A")]),
    ("Selection", &[("Select All", "Ctrl+A"), ("-", ""), ("Copy Line Up", ""), ("Copy Line Down", ""), ("Move Line Up", ""), ("Move Line Down", "")]),
    ("View", &[("Command Palette", "Ctrl+Shift+P"), ("-", ""), ("Explorer", "Ctrl+Shift+E"), ("Search", ""), ("Toggle Sidebar", "Ctrl+B"), ("Terminal", "Ctrl+J"), ("Chat", "Ctrl+Alt+B"), ("-", ""), ("Word Wrap", "")]),
    ("Go", &[("Go to File", "Ctrl+P"), ("Go to Line", "Ctrl+G"), ("-", ""), ("Next Editor", ""), ("Previous Editor", "")]),
    ("Run", &[("~Start Debugging", "F5"), ("Run Without Debugging", "Ctrl+F5"), ("~Stop Debugging", "Shift+F5"), ("~Restart Debugging", "Ctrl+Shift+F5"), ("-", ""), ("~Open Configurations", ""), ("~Add Configuration...", ""), ("-", ""), ("~Step Over", "F10"), ("~Step Into", "F11"), ("~Step Out", "Shift+F11"), ("~Continue", "F5"), ("-", ""), ("~Toggle Breakpoint", "F9"), ("~New Breakpoint", ""), ("-", ""), ("~Enable All Breakpoints", ""), ("~Disable All Breakpoints", ""), ("~Remove All Breakpoints", ""), ("-", ""), ("~Install Additional Debuggers...", "")]),
    ("Terminal", &[("New Terminal", ""), ("Run Build Task", "Ctrl+Shift+B"), ("Run Active File", "")]),
    ("Help", &[("Welcome", ""), ("Show All Commands", "Ctrl+Shift+P"), ("About", "")]),
];

struct App {
    find: Option<(String, String)>,
    found: (usize, Option<usize>), // next byte to search from, matched line
    extra: u8,
    panel: usize,
    changes: Vec<String>,
    log: String,
    message: String,
    ports: String,
    chat: bool,
    has_folder: bool,
    term_dir: PathBuf,
    auto_save: bool,
    word_wrap: bool,
    pending: Vec<egui::Event>,
    line_input: Option<String>,
    root: PathBuf,
    new_file: String,
    tabs: Vec<Tab>,
    active: usize,
    sidebar: bool,
    terminal: bool,
    command: String,
    output: String,
    tx: Sender<String>,
    rx: Receiver<String>,
    palette: Option<bool>, // Some(true) = commands, Some(false) = files
    query: String,
    files: Vec<PathBuf>,
    status: String,
    cursor: (usize, usize),
    confirm_close: Option<usize>,
    search_view: bool,
    search: String,
    results: Vec<(PathBuf, usize, String)>,
    goto: Option<usize>,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.extreme_bg_color = BG;
        v.selection.bg_fill = Color32::from_rgb(38, 79, 120);
        cc.egui_ctx.set_visuals(v);

        let given = std::env::args_os().nth(1).map(PathBuf::from);
        let file = given.clone().filter(|p| p.is_file());
        let arg = match &file {
            Some(f) => f.parent().map(Path::to_path_buf),
            None => given.filter(|p| p.is_dir()),
        };
        let has_folder = arg.is_some();
        let root = arg.unwrap_or_else(home);
        let (tx, rx) = channel();
        let mut app = Self {
            find: None,
            found: (0, None),
            extra: 0,
            panel: 3,
            changes: vec![],
            log: String::new(),
            message: String::new(),
            ports: String::new(),
            chat: true,
            has_folder,
            term_dir: root.clone(),
            auto_save: false,
            word_wrap: false,
            pending: vec![],
            line_input: None,
            root,
            new_file: String::new(),
            tabs: vec![],
            active: 0,
            sidebar: true,
            terminal: false,
            command: String::new(),
            output: String::new(),
            tx,
            rx,
            palette: None,
            query: String::new(),
            files: vec![],
            status: "Ready".into(),
            cursor: (1, 1),
            confirm_close: None,
            search_view: false,
            search: String::new(),
            results: vec![],
            goto: None,
        };
        if let Some(f) = file {
            app.open(f);
        }
        app
    }


    fn open(&mut self, path: PathBuf) {
        if let Some(i) = self.tabs.iter().position(|t| t.path == path) {
            self.active = i;
            return;
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                let crlf = text.contains("\r\n");
                let text = text.replace("\r\n", "\n");
                self.tabs.push(Tab { path, saved: text.clone(), text, crlf });
                self.active = self.tabs.len() - 1;
            }
            Err(e) => {
                self.status = format!("Cannot open file: {e}");
                rfd::MessageDialog::new()
                    .set_title("Cannot open file")
                    .set_description(format!("{}\n\n{e}", path.display()))
                    .show();
            }
        }
    }

    fn save(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            let out = if t.crlf { t.text.replace('\n', "\r\n") } else { t.text.clone() };
            match fs::write(&t.path, out) {
                Ok(_) => {
                    t.saved = t.text.clone();
                    self.status = format!("Saved {}", t.name());
                }
                Err(e) => self.status = format!("Save failed: {e}"),
            }
        }
    }

    fn close(&mut self, i: usize, force: bool) {
        let Some(t) = self.tabs.get(i) else { return };
        if t.dirty() && !force {
            self.confirm_close = Some(i);
            return;
        }
        self.tabs.remove(i);
        self.confirm_close = None;
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    fn run(&mut self, cmd: String, ctx: &egui::Context) {
        self.terminal = true;
        self.output.push_str(&format!("PS {}> {cmd}\n", self.term_dir.display()));
        if let Some(dir) = cmd.trim().strip_prefix("cd ") {
            let next = self.term_dir.join(dir.trim().trim_matches('"'));
            if next.is_dir() {
                self.term_dir = next.components().collect();
            } else {
                self.output.push_str("Folder not found\n");
            }
            return;
        }
        let (tx, ctx, root) = (self.tx.clone(), ctx.clone(), self.term_dir.clone());
        std::thread::spawn(move || {
            let (shell, flag) = if cfg!(windows) { ("powershell", "-Command") } else { ("sh", "-c") };
            let line = format!("{cmd} 2>&1");
            let mut command = Command::new(shell);
            command.current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                // pass quotes to cmd unchanged and don't pop up a console window
                command.args(["-NoProfile", flag]).arg(&line).creation_flags(0x0800_0000);
            }
            #[cfg(not(windows))]
            command.args([flag, line.as_str()]);
            let child = command.spawn();
            match child {
                Ok(mut c) => {
                    if let Some(out) = c.stdout.take() {
                        for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
                            let _ = tx.send(format!("{}\n", String::from_utf8_lossy(&line)));
                            ctx.request_repaint();
                        }
                    }
                    if let Some(s) = c.wait().ok().filter(|s| !s.success()) {
                        let _ = tx.send(format!("[{s}]\n"));
                    }
                }
                Err(e) => {
                    let _ = tx.send(format!("{e}\n"));
                }
            }
            ctx.request_repaint();
        });
    }

    fn set_folder(&mut self, p: Option<PathBuf>) {
        self.has_folder = p.is_some();
        self.root = p.unwrap_or_else(home);
        self.term_dir = self.root.clone();
        self.results.clear();
        self.refresh_git();
        self.sidebar = true;
        self.search_view = false;
    }

    fn save_as(&mut self) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        if let Some(p) = rfd::FileDialog::new().set_file_name(t.name()).save_file() {
            t.path = p;
            self.save();
        }
    }

    // edit the text line by line around the cursor line
    fn lines_op(&mut self, op: &str) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        let mut l: Vec<String> = t.text.split('\n').map(String::from).collect();
        let i = (self.cursor.0 - 1).min(l.len() - 1);
        match op {
            "Copy Line Up" | "Copy Line Down" => l.insert(i, l[i].clone()),
            "Move Line Up" if i > 0 => l.swap(i, i - 1),
            "Move Line Down" if i + 1 < l.len() => l.swap(i, i + 1),
            "Toggle Block Comment" => {
                let (a, b) = match t.path.extension().and_then(|e| e.to_str()) {
                    Some("html" | "htm" | "md") => ("<!-- ", " -->"),
                    Some("rs" | "js" | "ts" | "css" | "java" | "kt" | "c" | "cpp") => ("/* ", " */"),
                    _ => return,
                };
                l[i] = match l[i].strip_prefix(a).and_then(|x| x.strip_suffix(b)) {
                    Some(inner) => inner.to_string(),
                    None => format!("{a}{}{b}", l[i]),
                };
            }
            "Toggle Line Comment" => {
                let mark = match t.path.extension().and_then(|e| e.to_str()) {
                    Some("py" | "sh" | "toml" | "yml" | "yaml" | "ps1") => "# ",
                    Some("rs" | "js" | "ts" | "java" | "kt" | "c" | "cpp" | "cs" | "go") => "// ",
                    _ => return,
                };
                let body = l[i].trim_start().to_string();
                let indent = l[i][..l[i].len() - body.len()].to_string();
                let body = match body.strip_prefix(mark) {
                    Some(rest) => rest.to_string(),
                    None => format!("{mark}{body}"),
                };
                l[i] = indent + &body;
            }
            _ => {}
        }
        t.text = l.join("\n");
    }

    fn perform(&mut self, c: &str, ctx: &egui::Context) {
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        match c {
            "New File" => {
                if let Some(p) = rfd::FileDialog::new().save_file() {
                    match fs::write(&p, "") {
                        Ok(_) => self.open(p),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
            "Open File" => {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    self.open(p);
                }
            }
            "Open Folder" => self.pick_folder(),
            "Close Folder" => self.set_folder(None),
            "Save" => self.save(),
            "Save As" => self.save_as(),
            "Save All" => {
                let now = self.active;
                for i in 0..self.tabs.len() {
                    self.active = i;
                    self.save();
                }
                self.active = now;
            }
            "Auto Save" => self.auto_save = !self.auto_save,
            "Revert File" => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.text = t.saved.clone();
                }
            }
            "Close Editor" => self.close(self.active, false),
            "Exit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "Undo" => self.pending.push(key(Key::Z, Modifiers::COMMAND)),
            "Redo" => self.pending.push(key(Key::Y, Modifiers::COMMAND)),
            "Select All" => self.pending.push(key(Key::A, Modifiers::COMMAND)),
            "Cut" => self.pending.push(egui::Event::Cut),
            "Copy" => self.pending.push(egui::Event::Copy),
            "Paste" => {
                if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    self.pending.push(egui::Event::Paste(t));
                }
            }
            "Find in Files" | "Search" => {
                self.sidebar = true;
                self.search_view = true;
                self.extra = 0;
            }
            "Explorer" => {
                self.extra = 0;
                self.sidebar = true;
                self.search_view = false;
            }
            "Toggle Sidebar" => self.sidebar = !self.sidebar,
            "Terminal" => {
                self.terminal = !self.terminal;
                self.panel = 3;
            }
            "New Terminal" => {
                self.terminal = true;
                self.output.clear();
                self.term_dir = self.root.clone();
            }
            "Word Wrap" => self.word_wrap = !self.word_wrap,
            "Command Palette" | "Show All Commands" => self.open_palette(true),
            "Go to File" => self.open_palette(false),
            "Find" | "Replace" => {
                self.find.get_or_insert_with(Default::default);
            }
            "Go to Line" => self.line_input = Some(String::new()),
            "Next Editor" if !self.tabs.is_empty() => self.active = (self.active + 1) % self.tabs.len(),
            "Previous Editor" if !self.tabs.is_empty() => {
                self.active = (self.active + self.tabs.len() - 1) % self.tabs.len()
            }
            "Run Without Debugging" => {
                let rust = self.tabs.get(self.active).map_or(true, |t| t.path.extension().is_some_and(|e| e == "rs"));
                if rust {
                    self.save();
                    self.run("cargo run".into(), ctx);
                } else {
                    self.perform("Run Active File", ctx);
                }
            }
            "Chat" => self.chat = !self.chat,
            "Run Build Task" => {
                self.save();
                self.run("cargo build".into(), ctx);
            }
            "Run Active File" => {
                self.save();
                if let Some(t) = self.tabs.get(self.active) {
                    let tool = match t.path.extension().and_then(|e| e.to_str()) {
                        Some("py") => "python ",
                        Some("js") => "node ",
                        Some("html" | "htm") => "Start-Process ",
                        _ => "& ",
                    };
                    let cmd = format!("{tool}'{}'", t.path.display().to_string().replace('\'', "''"));
                    self.run(cmd, ctx);
                }
            }
            "Welcome" => self.active = self.tabs.len(),
            "About" => self.status = "RustCode 0.2, an editor written in Rust".into(),
            other => self.lines_op(other),
        }
    }

    fn open_palette(&mut self, commands: bool) {
        self.palette = Some(commands);
        self.query.clear();
        self.files.clear();
        if !commands && self.has_folder {
            walk(&self.root, &mut self.files);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers::COMMAND;
        let hit = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        let shift = cmd.plus(Modifiers::SHIFT);
        // shifted shortcuts first, so plain ones don't swallow them
        for (m, k, name) in [
            (cmd.plus(Modifiers::ALT), Key::B, "Chat"),
            (shift, Key::P, "Command Palette"),
            (shift, Key::F, "Find in Files"),
            (shift, Key::E, "Explorer"),
            (shift, Key::B, "Run Build Task"),
            (cmd, Key::P, "Go to File"),
            (cmd, Key::F, "Find"),
            (cmd, Key::H, "Replace"),
            (Modifiers::SHIFT.plus(Modifiers::ALT), Key::A, "Toggle Block Comment"),
            (cmd, Key::N, "New File"),
            (cmd, Key::O, "Open File"),
            (cmd, Key::S, "Save"),
            (cmd, Key::W, "Close Editor"),
            (cmd, Key::B, "Toggle Sidebar"),
            (cmd, Key::J, "Terminal"),
            (cmd, Key::G, "Go to Line"),
            (cmd, Key::Slash, "Toggle Line Comment"),
            (Modifiers::NONE, Key::F5, "Run Without Debugging"),
        ] {
            if hit(m, k) {
                self.perform(name, ctx);
            }
        }
        if hit(Modifiers::NONE, Key::Escape) {
            self.palette = None;
        }
    }

    fn palette_ui(&mut self, ctx: &egui::Context) {
        let Some(commands) = self.palette else { return };
        let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let (mut action, mut file) = (None, None);
        egui::Window::new("palette")
            .title_bar(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 40.0])
            .show(ctx, |ui| {
                ui.set_width(480.0);
                let hint = if commands { "Type a command" } else { "Search files by name" };
                ui.add(egui::TextEdit::singleline(&mut self.query).hint_text(hint).desired_width(f32::INFINITY))
                    .request_focus();
                let q = self.query.to_lowercase();
                let mut first = true;
                if commands {
                    let all = MENUS.iter().flat_map(|m| m.1).filter(|i| i.0 != "-" && !i.0.starts_with('~') && i.0.to_lowercase().contains(&q));
                    for (label, _) in all.take(14) {
                        if ui.selectable_label(first, *label).clicked() || (first && enter) {
                            action = Some(*label);
                        }
                        first = false;
                    }
                } else {
                    let matches = self.files.iter().filter_map(|p| {
                        let s = p.strip_prefix(&self.root).unwrap_or(p).display().to_string();
                        s.to_lowercase().contains(&q).then_some((p, s))
                    });
                    for (p, s) in matches.take(12) {
                        if ui.selectable_label(first, s).clicked() || (first && enter) {
                            file = Some(p.clone());
                        }
                        first = false;
                    }
                }
            });
        if action.is_some() || file.is_some() {
            self.palette = None;
        }
        if let Some(a) = action {
            self.perform(a, ctx);
        }
        if let Some(f) = file {
            self.open(f);
        }
    }

    fn pick_folder(&mut self) {
        if let Some(p) = rfd::FileDialog::new().pick_folder() {
            self.set_folder(Some(p));
        }
    }

    fn explorer(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("EXPLORER").small());
        if !self.has_folder {
            ui.label(RichText::new("No Folder Opened").strong());
            ui.label("You have not yet opened a folder.");
            let size = egui::vec2(ui.available_width(), 26.0);
            if ui.add_sized(size, egui::Button::new("Open Folder").fill(ACCENT)).clicked() {
                self.pick_folder();
            }
            ui.separator();
            self.outline(ui);
            return;
        }
        let folder = self.root.file_name().unwrap_or(self.root.as_os_str()).to_string_lossy().to_uppercase();
        ui.horizontal(|ui| {
            ui.label(RichText::new(folder).strong());
            if ui.small_button("Open Folder").clicked() {
                self.pick_folder();
            }
        });
        let r = ui.add(egui::TextEdit::singleline(&mut self.new_file).hint_text("New file name + Enter"));
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.new_file.is_empty() {
            let p = self.root.join(&self.new_file);
            // create_new never overwrites an existing file
            match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(_) => {
                    self.new_file.clear();
                    self.open(p);
                }
                Err(e) => self.status = format!("Cannot create file: {e}"),
            }
        }
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            tree(ui, &self.root, self.tabs.get(self.active).map(|t| t.path.as_path()), &mut clicked);
            ui.separator();
            self.outline(ui);
        });
        if let Some(p) = clicked {
            self.open(p);
        }
    }

    fn refresh_git(&mut self) {
        self.changes.clear();
        self.log.clear();
        if !self.has_folder {
            return;
        }
        match capture(&self.root, "git", &["status", "--porcelain"]) {
            Ok(out) => {
                self.changes = out.lines().map(String::from).collect();
                self.log = capture(&self.root, "git", &["log", "--graph", "--oneline", "-20"]).unwrap_or_default();
            }
            Err(e) => self.status = e.lines().next().unwrap_or("git failed").into(),
        }
    }

    fn scm_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("SOURCE CONTROL").small());
            if ui.small_button("⟳").clicked() {
                self.refresh_git();
            }
        });
        ui.add(egui::TextEdit::singleline(&mut self.message).hint_text("Commit message").desired_width(f32::INFINITY));
        let ready = !self.changes.is_empty() && !self.message.trim().is_empty();
        let size = egui::vec2(ui.available_width(), 26.0);
        let button = egui::Button::new("✔ Commit All").fill(ACCENT).min_size(size);
        if ui.add_enabled(ready, button).clicked() {
            let result = capture(&self.root, "git", &["add", "-A"])
                .and_then(|_| capture(&self.root, "git", &["commit", "-m", &self.message]));
            match result {
                Ok(_) => {
                    self.message.clear();
                    self.status = "Committed".into();
                }
                Err(e) => self.output.push_str(&e),
            }
            self.refresh_git();
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.collapsing(format!("Changes ({})", self.changes.len()), |ui| {
                for c in &self.changes {
                    ui.label(RichText::new(c).color(Color32::from_rgb(226, 192, 141)));
                }
            });
            ui.collapsing("Graph", |ui| ui.monospace(&self.log));
        });
    }

    fn ext_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("EXTENSIONS").small());
        ui.label("RustCode belum boleh memasang extension VS Code.");
        ui.separator();
        ui.label(RichText::new("BUILT-IN").small());
        for (name, about) in [
            ("Web Highlighting", "HTML, CSS, JavaScript, JSON"),
            ("Markdown", "Heading dan inline code"),
            ("Git", "Status, commit, graph"),
            ("PowerShell Terminal", "Jalankan arahan"),
        ] {
            ui.label(RichText::new(name).strong());
            ui.label(RichText::new(about).color(Color32::GRAY));
            ui.add_space(8.0);
        }
    }

    fn outline(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.tabs.get(self.active) else { return };
        let goto = &mut self.goto;
        ui.collapsing("Outline", |ui| {
            let md = t.path.extension().is_some_and(|e| e == "md");
            for (n, line) in t.text.lines().enumerate() {
                let l = line.trim_start();
                let hit = if md { l.starts_with('#') } else { ["fn ", "pub fn ", "def ", "class ", "function "].iter().any(|k| l.starts_with(k)) };
                if hit && ui.selectable_label(false, l).clicked() {
                    *goto = Some(n);
                }
            }
        });
    }

    fn search_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("SEARCH").small());
        let r = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search, then Enter"));
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && self.has_folder {
            self.results.clear();
            let q = self.search.to_lowercase();
            let mut files = vec![];
            walk(&self.root, &mut files);
            for p in files {
                if q.is_empty() || self.results.len() >= 200 {
                    break;
                }
                if fs::metadata(&p).map_or(true, |m| m.len() > 1_000_000) {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&p) else { continue };
                for (n, line) in text.lines().enumerate() {
                    if self.results.len() < 200 && line.to_lowercase().contains(&q) {
                        self.results.push((p.clone(), n, line.trim().chars().take(60).collect()));
                    }
                }
            }
        }
        ui.label(format!("{} results", self.results.len()));
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (p, n, line) in &self.results {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                if ui.selectable_label(false, format!("{name}:{}  {line}", n + 1)).clicked() {
                    clicked = Some((p.clone(), *n));
                }
            }
        });
        if let Some((p, n)) = clicked {
            self.open(p.clone());
            if self.tabs.get(self.active).is_some_and(|t| t.path == p) {
                self.goto = Some(n);
            }
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let (mut select, mut close) = (None, None);
        egui::Frame::none().fill(SIDE).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::horizontal().id_source("tabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(32.0);
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for (i, t) in self.tabs.iter().enumerate() {
                        let on = i == self.active;
                        let tab = egui::Frame::none()
                            .fill(if on { BG } else { SIDE })
                            .inner_margin(egui::Margin::symmetric(12.0, 7.0))
                            .show(ui, |ui| {
                                let title = egui::Label::new(file_label(&t.path, &t.name())).sense(egui::Sense::click());
                                if ui.add(title).clicked() {
                                    select = Some(i);
                                }
                                let mark = if t.dirty() { "●" } else { "×" };
                                if ui.add(egui::Button::new(mark).frame(false)).clicked() {
                                    close = Some(i);
                                }
                            });
                        if on {
                            let r = tab.response.rect;
                            ui.painter().hline(r.x_range(), r.top() + 1.0, egui::Stroke::new(1.5_f32, ACCENT));
                        }
                    }
                });
            });
        });
        if let Some(i) = select {
            self.active = i;
        }
        if let Some(i) = close {
            self.close(i, false);
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.label(RichText::new("RustCode").size(40.0).color(Color32::DARK_GRAY));
                ui.label("Go to File: Ctrl+P");
                ui.label("Show All Commands: Ctrl+Shift+P");
            });
            return;
        };
        let crumbs: Vec<_> = tab
            .path
            .iter()
            .map(|c| c.to_string_lossy())
            .filter(|c| c != "\\" && c != "/")
            .collect();
        ui.label(RichText::new(format!("    {}", crumbs.join("  >  "))).color(Color32::GRAY));
        let lang = tab.path.extension().and_then(|e| e.to_str()).unwrap_or("txt").to_lowercase();
        let wrap = self.word_wrap || matches!(lang.as_str(), "md" | "txt");
        let editor_id = egui::Id::new(&tab.path);
        if !self.pending.is_empty() {
            let events = std::mem::take(&mut self.pending);
            ui.memory_mut(|m| m.request_focus(editor_id));
            ui.input_mut(|i| i.events.extend(events));
        }
        let theme = CodeTheme::dark();
        let area = ui.available_rect_before_wrap();
        let width = if wrap { (area.width() - 180.0).max(200.0) } else { f32::INFINITY };
        let mut layouter = |ui: &egui::Ui, s: &str, _: f32| {
            let mut job = match lang.as_str() {
                "md" => markdown(s),
                "html" | "htm" | "css" | "js" | "ts" | "json" => web(s),
                _ => highlight(ui.ctx(), &theme, s, &lang),
            };
            job.wrap.max_width = width;
            ui.fonts(|f| f.layout_job(job))
        };
        let cursor = &mut self.cursor;
        let goto = self.goto.take();
        let finding = self.find.is_some();
        let mark = self.found.1.filter(|_| finding);
        let scrolled = egui::ScrollArea::new([!wrap, true])
            .id_source(&tab.path)
            .auto_shrink(false)
            .max_width(area.width() - 90.0)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(64.0);
                    let out = egui::TextEdit::multiline(&mut tab.text)
                        .id(editor_id)
                        .code_editor()
                        .frame(false)
                        .desired_width(if wrap { width } else { f32::INFINITY })
                        .desired_rows(30)
                        .layouter(&mut layouter)
                        .show(ui);
                    // line numbers follow the laid-out rows, so wrapped lines stay aligned
                    let (mut n, mut start) = (1, true);
                    for row in &out.galley.rows {
                        if start {
                            let at = egui::pos2(out.galley_pos.x - 24.0, out.galley_pos.y + row.rect.top());
                            let color = if n == cursor.0 { Color32::WHITE } else { Color32::DARK_GRAY };
                            ui.painter().text(at, egui::Align2::RIGHT_TOP, n, egui::FontId::monospace(12.0), color);
                            n += 1;
                        }
                        start = row.ends_with_newline;
                    }
                    if let Some(line) = mark {
                        let at = tab.text.split('\n').take(line).map(|l| l.chars().count() + 1).sum();
                        let c = out.galley.from_ccursor(egui::text::CCursor::new(at));
                        let r = out.galley.pos_from_cursor(&c).translate(out.galley_pos.to_vec2());
                        let row = egui::Rect::from_x_y_ranges(ui.clip_rect().x_range(), r.y_range());
                        ui.painter().rect_filled(row, 0.0, Color32::from_rgba_unmultiplied(234, 180, 60, 40));
                    }
                    if let Some(line) = goto {
                        let at = tab.text.split('\n').take(line).map(|l| l.chars().count() + 1).sum();
                        let cc = egui::text::CCursor::new(at);
                        let mut state = out.state.clone();
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(cc)));
                        state.store(ui.ctx(), out.response.id);
                        if !finding {
                        out.response.request_focus();
                    }
                        let r = out.galley.pos_from_cursor(&out.galley.from_ccursor(cc));
                        ui.scroll_to_rect(r.translate(out.galley_pos.to_vec2()), Some(egui::Align::Center));
                    }
                    if let Some(c) = out.cursor_range {
                        *cursor = (c.primary.pcursor.paragraph + 1, c.primary.pcursor.offset + 1);
                    }
                });
            });
        // minimap
        let x = area.right() - 84.0;
        let count = tab.text.lines().count().max(1);
        let step = (area.height() / count as f32).min(2.0);
        let map = egui::Rect::from_min_size(egui::pos2(x, area.top()), egui::vec2(84.0, step * count as f32));
        for (i, line) in tab.text.lines().enumerate() {
            let indent = (line.len() - line.trim_start().len()).min(60);
            let body = line.trim_start();
            let len = body.len().min(80 - indent);
            let color = match body.chars().next() {
                Some('<' | '#' | '.') => Color32::from_rgb(70, 120, 170),
                Some('/' | '*') => Color32::from_rgb(80, 120, 70),
                Some('"' | '\'') => Color32::from_rgb(160, 115, 95),
                _ => Color32::from_gray(90),
            };
            let min = egui::pos2(x + indent as f32, area.top() + i as f32 * step);
            ui.painter().rect_filled(egui::Rect::from_min_size(min, egui::vec2(len as f32, step * 0.7)), 0.0, color);
        }
        let total = scrolled.content_size.y.max(1.0);
        let top = area.top() + scrolled.state.offset.y / total * map.height();
        let shown = (scrolled.inner_rect.height() / total).min(1.0) * map.height();
        let slider = egui::Rect::from_min_size(egui::pos2(x, top), egui::vec2(84.0, shown));
        ui.painter().rect_filled(slider, 0.0, Color32::from_white_alpha(12));
        let click = ui.interact(map, editor_id.with("minimap"), egui::Sense::click());
        if let Some(p) = click.interact_pointer_pos().filter(|_| click.clicked()) {
            self.goto = Some(((p.y - area.top()) / step) as usize);
        }
    }
}

fn markdown(s: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let blue = Color32::from_rgb(86, 182, 255);
    let mut add = |t: &str, c: Color32| {
        job.append(t, 0.0, egui::TextFormat::simple(egui::FontId::monospace(12.0), c));
    };
    for line in s.split_inclusive('\n') {
        if line.starts_with('#') {
            add(line, blue);
            continue;
        }
        let number = line.find(". ").filter(|&i| i > 0 && line[..i].bytes().all(|b| b.is_ascii_digit()));
        let start = number.map_or(0, |i| i + 1);
        add(&line[..start], Color32::from_rgb(230, 150, 80));
        for (i, part) in line[start..].split('`').enumerate() {
            if i > 0 {
                add("`", Color32::GRAY);
            }
            add(part, if i % 2 == 1 { blue } else { Color32::from_gray(204) });
        }
    }
    job
}

fn file_label(p: &Path, name: &str) -> egui::text::LayoutJob {
    let (icon, color) = match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => ("<>", Color32::from_rgb(227, 121, 51)),
        "bat" | "cmd" | "exe" => ("⊞", Color32::from_rgb(70, 160, 240)),
        "py" => ("py", Color32::from_rgb(90, 160, 220)),
        "rs" => ("rs", Color32::from_rgb(220, 140, 90)),
        "js" => ("JS", Color32::from_rgb(230, 210, 80)),
        "md" => ("ⓘ", Color32::from_rgb(90, 180, 230)),
        _ => ("≡", Color32::GRAY),
    };
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::proportional(13.0);
    job.append(icon, 0.0, egui::TextFormat::simple(font.clone(), color));
    job.append(name, 6.0, egui::TextFormat::simple(font, Color32::from_gray(204)));
    job
}

// small tokenizer for HTML, CSS, JS and JSON
fn web(s: &str) -> egui::text::LayoutJob {
    let rgb = Color32::from_rgb;
    let (plain, blue, orange, green) = (Color32::from_gray(204), rgb(86, 156, 214), rgb(206, 145, 120), rgb(106, 153, 85));
    let mut job = egui::text::LayoutJob::default();
    let mut i = 0;
    while i < s.len() {
        let r = &s[i..];
        let c = r.chars().next().unwrap();
        let until = |end: &str, from: usize| r[from..].find(end).map_or(r.len(), |n| n + from + end.len());
        let word = |ch: char| ch.is_alphanumeric() || ch == '-' || ch == '_';
        let (n, color) = if r.starts_with("<!--") {
            (until("-->", 4), green)
        } else if r.starts_with("/*") {
            (until("*/", 2), green)
        } else if r.starts_with("//") && !s[..i].ends_with(':') {
            (r.find('\n').unwrap_or(r.len()), green)
        } else if matches!(c, '"' | '\'' | '`') {
            let end = r[1..].find(|x| x == c || x == '\n').map_or(r.len(), |n| n + 2);
            (end, orange)
        } else if c == '<' && r[1..].starts_with(|x: char| x == '/' || x == '!' || x.is_alphabetic()) {
            let end = r[1..].find(|x: char| !word(x) && x != '/' && x != '!').map_or(r.len(), |n| n + 1);
            (end, blue)
        } else if word(c) || c == '#' {
            let end = r[c.len_utf8()..].find(|x: char| !word(x)).map_or(r.len(), |n| n + c.len_utf8());
            let next = r[end..].trim_start();
            let color = if c.is_ascii_digit() || c == '#' {
                rgb(181, 206, 168)
            } else if ["const", "let", "var", "function", "return", "if", "else", "for", "while", "new", "await", "async"].contains(&&r[..end]) {
                rgb(197, 134, 192)
            } else if next.starts_with('(') {
                rgb(220, 220, 170)
            } else if next.starts_with(':') || next.starts_with('=') {
                rgb(156, 220, 254)
            } else {
                plain
            };
            (end, color)
        } else if "{}()[]".contains(c) {
            (1, rgb(255, 215, 0))
        } else {
            (c.len_utf8(), plain)
        };
        job.append(&r[..n], 0.0, egui::TextFormat::simple(egui::FontId::monospace(12.0), color));
        i += n;
    }
    job
}

fn branch(root: &Path) -> Option<String> {
    let head = root.ancestors().find_map(|d| fs::read_to_string(d.join(".git/HEAD")).ok())?;
    Some(head.trim().rsplit('/').next()?.chars().take(30).collect())
}

fn icon(ui: &mut egui::Ui, kind: usize, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(46.0, 44.0), egui::Sense::click());
    let color = if on || resp.hovered() { Color32::WHITE } else { Color32::GRAY };
    let st = egui::Stroke::new(1.5_f32, color);
    let c = rect.center();
    let p = ui.painter();
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    let boxed = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_stroke(egui::Rect::from_min_size(at(x, y), egui::vec2(w, h)), 1.0, st);
    };
    let line = |a: f32, b: f32, x: f32, y: f32| {
        p.line_segment([at(a, b), at(x, y)], st);
    };
    match kind {
        0 => {
            boxed(-4.0, -10.0, 13.0, 16.0);
            boxed(-9.0, -5.0, 13.0, 16.0);
        }
        1 => {
            p.circle_stroke(at(2.0, -2.0), 7.0, st);
            line(-3.0, 3.0, -9.0, 10.0);
        }
        2 => {
            for (x, y) in [(-5.0, -8.0), (-5.0, 8.0), (7.0, -4.0)] {
                p.circle_stroke(at(x, y), 3.0, st);
            }
            line(-5.0, -5.0, -5.0, 5.0);
            line(7.0, -1.0, -3.0, 6.0);
        }
        3 => {
            line(-6.0, -10.0, 9.0, 0.0);
            line(9.0, 0.0, -6.0, 10.0);
            line(-6.0, 10.0, -6.0, -10.0);
        }
        5 => {
            boxed(-9.0, -7.0, 8.0, 8.0);
            boxed(-9.0, 2.0, 8.0, 8.0);
            boxed(0.0, 2.0, 8.0, 8.0);
            boxed(2.0, -11.0, 8.0, 8.0);
        }
        _ => {
            p.circle_stroke(c, 7.0, st);
            p.circle_stroke(c, 2.5, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                line(a.cos() * 7.0, a.sin() * 7.0, a.cos() * 10.0, a.sin() * 10.0);
            }
        }
    }
    if on {
        p.vline(rect.left() + 1.0, rect.y_range(), egui::Stroke::new(2.0_f32, ACCENT));
    }
    resp
}

fn capture(dir: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().map_err(|e| format!("{program}: {e}\n"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if o.status.success() {
        Ok(text(&o.stdout))
    } else {
        Err(text(&o.stderr) + &text(&o.stdout))
    }
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map_or_else(|| ".".into(), PathBuf::from)
}

fn entries(dir: &Path) -> Vec<(PathBuf, bool)> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.path(), e.file_type().map(|t| t.is_dir()).unwrap_or(false)))
        .collect();
    v.sort_by_key(|(p, d)| (!*d, p.file_name().map(|n| n.to_ascii_lowercase())));
    v
}

fn skip(p: &Path) -> bool {
    matches!(p.file_name().and_then(|n| n.to_str()), Some(".git" | "target" | "node_modules"))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for (p, is_dir) in entries(dir) {
        if out.len() >= 5000 {
            return;
        }
        if !is_dir {
            out.push(p);
        } else if !skip(&p) {
            walk(&p, out);
        }
    }
}

fn tree(ui: &mut egui::Ui, dir: &Path, active: Option<&Path>, clicked: &mut Option<PathBuf>) {
    for (p, is_dir) in entries(dir) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if is_dir {
            egui::CollapsingHeader::new(name).id_source(&p).show(ui, |ui| tree(ui, &p, active, clicked));
        } else if ui.selectable_label(active == Some(p.as_path()), file_label(&p, &name)).clicked() {
            *clicked = Some(p);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(s) = self.rx.try_recv() {
            self.output.push_str(&s);
        }
        // keep the terminal buffer small
        if self.output.len() > 100_000 {
            let mut cut = self.output.len() - 80_000;
            while !self.output.is_char_boundary(cut) {
                cut += 1;
            }
            self.output.drain(..cut);
        }
        // don't lose unsaved work when the window is closed
        if ctx.input(|i| i.viewport().close_requested()) && self.tabs.iter().any(Tab::dirty) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.status = "Unsaved changes: save or close those tabs first".into();
        }
        for dropped in ctx.input(|i| i.raw.dropped_files.clone()) {
            match dropped.path {
                Some(p) if p.is_dir() => self.set_folder(Some(p)),
                Some(p) => self.open(p),
                None => {}
            }
        }
        self.shortcuts(ctx);
        if self.auto_save && self.tabs.get(self.active).is_some_and(Tab::dirty) {
            self.save();
        }
        if let Some((mut what, mut with)) = self.find.take() {
            let mut keep = true;
            egui::Window::new("Find / Replace").collapsible(false).resizable(false).anchor(egui::Align2::RIGHT_TOP, [-20.0, 70.0]).show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut what).hint_text("Find"));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add(egui::TextEdit::singleline(&mut with).hint_text("Replace"));
                ui.horizontal(|ui| {
                    let next = ui.button("Next").clicked() || enter;
                    let all = ui.button("Replace All").clicked();
                    keep = !ui.button("Close").clicked();
                    let Some(t) = self.tabs.get_mut(self.active) else { return };
                    if next && !what.is_empty() {
                        let from = self.found.0;
                        let hit = t.text.get(from..).and_then(|x| x.find(&what)).map(|i| i + from).or_else(|| t.text.find(&what));
                        if let Some(at) = hit {
                            let line = t.text[..at].matches('\n').count();
                            self.found = (at + what.len(), Some(line));
                            self.goto = Some(line);
                        } else {
                            self.found.1 = None;
                            self.status = "No results".into();
                        }
                    }
                    if all && !what.is_empty() {
                        self.status = format!("Replaced {}", t.text.matches(&what).count());
                        t.text = t.text.replace(&what, &with);
                    }
                });
                if enter {
                    r.request_focus();
                }
                if let Some(n) = self.found.1 {
                    ui.label(format!("Line {}", n + 1));
                }
            });
            if keep {
                self.find = Some((what, with));
            } else {
                self.found = (0, None);
            }
        }
        if let Some(mut n) = self.line_input.take() {
            let mut keep = true;
            egui::Window::new("Go to Line").collapsible(false).anchor(egui::Align2::CENTER_TOP, [0.0, 40.0]).show(ctx, |ui| {
                let r = ui.text_edit_singleline(&mut n);
                if r.lost_focus() {
                    if let Ok(line) = n.trim().parse::<usize>() {
                        self.goto = Some(line.saturating_sub(1));
                    }
                    keep = false;
                }
                r.request_focus();
            });
            if keep {
                self.line_input = Some(n);
            }
        }
        self.palette_ui(ctx);

        egui::TopBottomPanel::top("menu")
            .frame(egui::Frame::none().fill(SIDE).inner_margin(6.0))
            .show(ctx, |ui| {
                let mut action = None;
                let mut quick = false;
                egui::menu::bar(ui, |ui| {
                    for (title, items) in MENUS {
                        ui.menu_button(*title, |ui| {
                            ui.set_min_width(240.0);
                            for (label, keys) in *items {
                                if *label == "-" {
                                    ui.separator();
                                    continue;
                                }
                                if let Some(name) = label.strip_prefix('~') {
                                    ui.add_enabled(false, egui::Button::new(name).shortcut_text(*keys));
                                    continue;
                                }
                                let on = (*label == "Auto Save" && self.auto_save) || (*label == "Word Wrap" && self.word_wrap);
                                let text = if on { format!("✔ {label}") } else { label.to_string() };
                                if ui.add(egui::Button::new(text).shortcut_text(*keys)).clicked() {
                                    action = Some(*label);
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    ui.add_space((ui.available_width() * 0.2).max(10.0));
                    let name = self.root.file_name().unwrap_or_default().to_string_lossy();
                    let size = egui::vec2((ui.available_width() * 0.6).min(560.0), 22.0);
                    if ui.add_sized(size, egui::Button::new(format!("🔍 Search {name}"))).clicked() {
                        quick = true;
                    }
                });
                if quick {
                    self.open_palette(false);
                }
                if let Some(a) = action {
                    self.perform(a, ctx);
                }
            });

        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::none().fill(SIDE).inner_margin(6.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(b) = branch(&self.root) {
                        ui.label(format!("⎇ {b}"));
                    }
                    ui.label(&self.status);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        if let Some(t) = self.tabs.get(self.active) {
                            let ext = t.path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
                            ui.label(match ext.as_str() {
                                "md" => "Markdown",
                                "rs" => "Rust",
                                "py" => "Python",
                                "js" => "JavaScript",
                                "json" => "JSON",
                                "" | "txt" => "Plain Text",
                                other => other,
                            });
                            ui.label(if t.crlf { "CRLF" } else { "LF" });
                            ui.label("UTF-8");
                            let spaces = t.text.lines().find(|l| l.starts_with("  ")).map_or(4, |l| l.len() - l.trim_start_matches(' ').len());
                            ui.label(format!("Spaces: {spaces}"));
                            ui.label(format!("Ln {}, Col {}", self.cursor.0, self.cursor.1));
                        }
                    });
                });
            });

        egui::SidePanel::left("activity")
            .exact_width(46.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(SIDE))
            .show(ctx, |ui| {
                for (kind, search, tip) in [(0, false, "Explorer"), (1, true, "Search")] {
                    let on = self.sidebar && self.search_view == search;
                    let on = on && self.extra == 0;
                    if icon(ui, kind, on).on_hover_text(tip).clicked() {
                        self.extra = 0;
                        self.sidebar = !on;
                        self.search_view = search;
                    }
                }
                let on = self.sidebar && self.extra == 1;
                let git = icon(ui, 2, on).on_hover_text("Source Control");
                if !self.changes.is_empty() {
                    let at = git.rect.right_bottom() - egui::vec2(12.0, 12.0);
                    ui.painter().circle_filled(at, 8.0, ACCENT);
                    ui.painter().text(at, egui::Align2::CENTER_CENTER, self.changes.len().min(99), egui::FontId::proportional(10.0), Color32::WHITE);
                }
                if git.clicked() {
                    self.sidebar = !on;
                    self.extra = 1;
                    self.refresh_git();
                }
                if icon(ui, 3, false).on_hover_text("Cargo run (F5)").clicked() {
                    self.perform("Run Without Debugging", ctx);
                }
                let on = self.sidebar && self.extra == 2;
                if icon(ui, 5, on).on_hover_text("Extensions").clicked() {
                    self.sidebar = !on;
                    self.extra = 2;
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    if icon(ui, 4, false).on_hover_text("Commands").clicked() {
                        self.open_palette(true);
                    }
                });
            });

        if self.sidebar {
            egui::SidePanel::left("side")
                .default_width(220.0)
                .frame(egui::Frame::none().fill(SIDE).inner_margin(8.0))
                .show(ctx, |ui| {
                    if self.extra == 1 {
                        self.scm_ui(ui)
                    } else if self.extra == 2 {
                        self.ext_ui(ui)
                    } else if self.search_view {
                        self.search_ui(ui)
                    } else {
                        self.explorer(ui)
                    }
                });
        }

        if self.chat {
            egui::SidePanel::right("chat")
                .default_width(300.0)
                .frame(egui::Frame::none().fill(SIDE).inner_margin(10.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Chat").color(Color32::WHITE).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new("×").frame(false)).clicked() {
                                self.chat = false;
                            }
                        });
                    });
                    ui.separator();
                    ui.label("Sessions");
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        let mut empty = String::new();
                        ui.add_enabled(false, egui::TextEdit::multiline(&mut empty).hint_text("AI belum disambungkan").desired_width(f32::INFINITY).desired_rows(2));
                        if let Some(t) = self.tabs.get(self.active) {
                            ui.label(RichText::new(format!("+ {}", t.name())).italics().color(Color32::GRAY));
                        }
                    });
                });
        }

        if self.terminal {
            egui::TopBottomPanel::bottom("term")
                .resizable(true)
                .default_height(180.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (n, name) in ["PROBLEMS", "OUTPUT", "DEBUG CONSOLE", "TERMINAL", "PORTS"].iter().enumerate() {
                            let on = self.panel == n;
                            let color = if on { Color32::WHITE } else { Color32::GRAY };
                            let tab = egui::Label::new(RichText::new(*name).color(color)).sense(egui::Sense::click());
                            let r = ui.add(tab);
                            if r.clicked() {
                                self.panel = n;
                            }
                            if on {
                                ui.painter().hline(r.rect.x_range(), r.rect.bottom() + 3.0, egui::Stroke::new(1.5_f32, ACCENT));
                            }
                            ui.add_space(8.0);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                self.terminal = false;
                            }
                            if ui.small_button("Clear").clicked() {
                                self.output.clear();
                            }
                            ui.label("powershell");
                        });
                    });
                    ui.add_space(4.0);
                    match self.panel {
                        0 => {
                            ui.label("Pemeriksaan ralat belum disokong.");
                            return;
                        }
                        1 => {
                            ui.label(&self.status);
                            return;
                        }
                        2 => {
                            ui.label("Debugger belum disokong.");
                            return;
                        }
                        4 => {
                            if ui.button("Show listening ports").clicked() {
                                self.ports = capture(&self.root, "netstat", &["-an"])
                                    .unwrap_or_else(|e| e)
                                    .lines()
                                    .filter(|l| l.contains("LISTEN"))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                            }
                            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| ui.monospace(&self.ports));
                            return;
                        }
                        _ => {}
                    }
                    egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                        ui.monospace(self.output.trim_end());
                        ui.horizontal(|ui| {
                            ui.monospace(format!("PS {}>", self.term_dir.display()));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.command)
                                    .font(egui::TextStyle::Monospace)
                                    .frame(false)
                                    .desired_width(f32::INFINITY),
                            );
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                let c = std::mem::take(&mut self.command);
                                if !c.is_empty() {
                                    self.run(c, ctx);
                                }
                                r.request_focus();
                            }
                        });
                    });
                });
        }

        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| self.editor(ui));

        if let Some(i) = self.confirm_close {
            egui::Window::new("Unsaved changes")
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Discard changes to this file?");
                    ui.horizontal(|ui| {
                        if ui.button("Discard").clicked() {
                            self.confirm_close = None;
                            self.close(i, true);
                        }
                        if ui.button("Keep editing").clicked() {
                            self.confirm_close = None;
                        }
                    });
                });
        }
    }
}
