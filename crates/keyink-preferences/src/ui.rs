mod files;
mod native;
mod template;
#[cfg(test)]
mod tests;

use keyink_windows::settings::{FifthKey, Orientation, Settings, user_path};
use native::Dialog;
use std::path::Path;

const SAVE: u16 = 1;
const CANCEL: u16 = 2;
const RESET: u16 = 3;
const MENU: u16 = 4;
const TITLE: u16 = 5;
const HINT: u16 = 6;
const STATUS: u16 = 7;
const SEARCH: u16 = 12;
const CLEAR: u16 = 13;
const MODIFIED: u16 = 14;
const OPEN: u16 = 15;
const IMPORT: u16 = 16;
const EXPORT: u16 = 17;
const ONE: u16 = 1000;
const MARK: u16 = 2000;
const LABEL_OFFSET: u16 = 3000;
const UNIQUE: u16 = 100;
const REMEMBER: u16 = 101;
const FIFTH: u16 = 102;
const CHINESE: u16 = 200;
const DOT: u16 = 201;
const SHIFT: u16 = 300;
const PERIOD: u16 = 301;
const SIZE: u16 = 400;
const DIRECTION: u16 = 401;

const OPTIONS: &[(u16, &str, &str)] = &[
    (UNIQUE, "四码唯一自动上屏", "input.autoCommitUnique"),
    (REMEMBER, "按应用记忆中英文", "input.rememberLanguagePerApp"),
    (FIFTH, "第五码", "input.fifthKey"),
    (CHINESE, "默认中文标点", "punctuation.chinese"),
    (DOT, "数字后保留半角点号", "punctuation.asciiDotAfterDigit"),
    (SHIFT, "单按 Shift 切换中英文", "shortcuts.shiftToggle"),
    (PERIOD, "Ctrl + 句点切换标点", "shortcuts.ctrlPeriod"),
    (SIZE, "每页候选数", "candidate.pageSize"),
    (DIRECTION, "排列方向", "candidate.orientation"),
];

fn row(id: u16) -> u16 {
    64 + (id % 100) * 27
}

fn category(id: u16) -> usize {
    usize::from(id / 100 - 1)
}

fn index(s: Settings, id: u16) -> usize {
    match id {
        UNIQUE => s.auto_commit_unique.into(),
        REMEMBER => s.remember_language_per_app.into(),
        CHINESE => s.chinese_punctuation.into(),
        DOT => s.ascii_dot_after_digit.into(),
        SHIFT => s.shift_toggle.into(),
        PERIOD => s.ctrl_period.into(),
        SIZE => usize::from(s.page_size - 1),
        DIRECTION => (s.orientation == Orientation::Vertical).into(),
        FIFTH => match s.fifth_key {
            FifthKey::Visible => 0,
            FifthKey::First => 1,
            FifthKey::Wait => 2,
        },
        _ => 0,
    }
}

const PAGES: [(&str, &str, &str); 4] = [
    (
        "输入",
        "input",
        "第五码用于处理已有候选的四码组合。语言记忆仅在应用进程内有效。",
    ),
    (
        "标点",
        "punctuation",
        "数字后使用半角点号，方便输入 3.14、版本号和 IP 地址。",
    ),
    (
        "快捷键",
        "shortcuts",
        "单按 Shift 会取消当前组合。切换标点请使用主键盘的句点键。",
    ),
    (
        "候选窗",
        "candidate",
        "每页最多显示 9 项。可按对应数字键选词。",
    ),
];
const INVALID: &str = "无法读取配置，请检查 settings.json。原文件已保留。";
const FAILED: &str = "无法创建设置窗口。";
type Result<T> = std::result::Result<T, &'static str>;

struct Editor<'a> {
    dialog: Dialog,
    path: &'a Path,
    original: Settings,
    hits: Vec<u16>,
}

impl<'a> Editor<'a> {
    fn open(path: &'a Path) -> Result<Self> {
        let original = Settings::load(path).map_err(|_| INVALID)?;
        let dialog = Dialog::new().ok_or(FAILED)?;
        for (id, labels) in [
            (
                FIFTH,
                &["提交当前页首项", "提交全部候选首项", "等待手动选择"][..],
            ),
            (SIZE, &["1", "2", "3", "4", "5", "6", "7", "8", "9"]),
            (DIRECTION, &["横排", "竖排"]),
        ] {
            for label in labels {
                if !dialog.add(id, label) {
                    return Err(FAILED);
                }
            }
        }
        let mut editor = Self {
            dialog,
            path,
            original,
            hits: Vec::new(),
        };
        editor.populate(original);
        editor.refresh()?;
        editor
            .dialog
            .text(STATUS, "保存后，请完全退出并重新打开目标应用。");
        Ok(editor)
    }

    fn set(&self, id: u16, index: usize) {
        self.dialog.selection(id, Some(index));
    }

    fn get(&self, id: u16) -> usize {
        self.dialog.selection(id, None)
    }

    fn refresh(&mut self) -> Result<()> {
        let query = self.dialog.query();
        let selected = self.get(MENU);
        let previous = self.hits.get(selected).copied();
        self.hits.clear();
        self.dialog.clear_menu();
        let mut next = 0;
        if query.is_empty() {
            for (name, _, _) in PAGES {
                if !self.dialog.add(MENU, name) {
                    return Err(FAILED);
                }
            }
            next = previous.map(category).unwrap_or_else(|| selected.min(3));
            if selected == usize::MAX {
                next = 0;
            }
        } else {
            for &(id, label, key) in OPTIONS {
                let group = PAGES[category(id)].0;
                let text = format!("{group} {label} {key}").to_ascii_lowercase();
                let matches = query.split_whitespace().all(|term| match term {
                    "@modified" => self.get(id) != index(Settings::default(), id),
                    _ => text.contains(term),
                });
                if matches {
                    if previous == Some(id) {
                        next = self.hits.len();
                    }
                    let short = match id {
                        UNIQUE => "唯一自动上屏",
                        REMEMBER => "记忆中英文",
                        DOT => "数字后点号",
                        SHIFT => "Shift 切换",
                        PERIOD => "Ctrl + 句点",
                        _ => label,
                    };
                    if !self.dialog.add(MENU, short) {
                        return Err(FAILED);
                    }
                    self.hits.push(id);
                }
            }
        }
        self.set(MENU, next);
        self.page()
    }

    fn page(&self) -> Result<()> {
        let selected = self.get(MENU);
        let searching = !self.dialog.query().is_empty();
        let hit = self.hits.get(selected).copied();
        let mut title = String::from("没有匹配项");
        let mut hint = "可按中文、JSON 键名或 @modified 搜索。";
        if !searching {
            let (name, key, description) = PAGES.get(selected).ok_or(FAILED)?;
            title = format!("{name}    /    {key}");
            hint = description;
        }
        for &(id, _, key) in OPTIONS {
            let visible = if searching {
                hit == Some(id)
            } else {
                category(id) == selected
            };
            if visible && searching {
                title = format!("{}    /    {key}", PAGES[category(id)].0);
                hint = PAGES[category(id)].2;
            }
            for control in [id, id + ONE, id + MARK] {
                self.dialog.visible(control, visible);
            }
            if matches!(id, SIZE | DIRECTION | FIFTH) {
                self.dialog.visible(id + LABEL_OFFSET, visible);
            }
            let current = self.get(id);
            let marker = match current {
                v if v != index(self.original, id) => "未保存",
                v if v != index(Settings::default(), id) => "已修改",
                _ => "",
            };
            self.dialog.text(id + MARK, marker);
        }
        self.dialog.text(TITLE, &title);
        self.dialog.text(HINT, hint);
        Ok(())
    }

    fn populate(&self, s: Settings) {
        for &(id, _, _) in OPTIONS {
            self.set(id, index(s, id));
        }
    }

    fn read(&self) -> Result<Settings> {
        Ok(Settings {
            auto_commit_unique: self.get(UNIQUE) == 1,
            remember_language_per_app: self.get(REMEMBER) == 1,
            chinese_punctuation: self.get(CHINESE) == 1,
            ascii_dot_after_digit: self.get(DOT) == 1,
            shift_toggle: self.get(SHIFT) == 1,
            ctrl_period: self.get(PERIOD) == 1,
            page_size: match self.get(SIZE) {
                n @ 0..=8 => n as u8 + 1,
                _ => return Err(FAILED),
            },
            orientation: match self.get(DIRECTION) {
                0 => Orientation::Horizontal,
                1 => Orientation::Vertical,
                _ => return Err(FAILED),
            },
            fifth_key: match self.get(FIFTH) {
                0 => FifthKey::Visible,
                1 => FifthKey::First,
                2 => FifthKey::Wait,
                _ => return Err(FAILED),
            },
            ..Settings::default()
        })
    }

    fn command(&mut self, id: u16) -> Result<bool> {
        match id {
            MENU => self.page()?,
            SEARCH => self.refresh()?,
            CLEAR | MODIFIED => {
                let query = match id {
                    MODIFIED => "@modified",
                    _ => "",
                };
                self.dialog.text(SEARCH, query);
                self.refresh()?;
            }
            OPEN => self.open_json()?,
            IMPORT | EXPORT => {
                if let Some(path) = self.choose(id == EXPORT)? {
                    if id == IMPORT {
                        self.import(&path)?;
                    } else {
                        self.export(&path)?;
                    }
                }
            }
            RESET => {
                self.populate(Settings::default());
                self.refresh()?;
                self.dialog.text(STATUS, "已恢复默认值。点击保存后生效。");
            }
            CANCEL => return Ok(true),
            SAVE => {
                let next = self.read()?;
                if Settings::load(self.path).map_err(|_| INVALID)? != self.original {
                    return Err("配置已在外部修改。请取消并重新打开设置。");
                }
                next.save(self.path)
                    .map_err(|_| "保存失败，请检查文件权限。")?;
                self.original = next;
                return Ok(true);
            }
            _ => {
                if let Some(&(option, _, _)) = OPTIONS.iter().find(|item| item.0 + ONE == id) {
                    self.set(option, index(Settings::default(), option));
                }
                if self.dialog.query().contains("@modified") {
                    self.refresh()?;
                } else {
                    self.page()?;
                }
            }
        }
        Ok(false)
    }
}

fn run() -> Result<()> {
    let path = user_path().map_err(|_| INVALID)?;
    let mut editor = Editor::open(&path)?;
    editor.dialog.show();
    while let Some(id) = editor.dialog.next() {
        match editor.command(id) {
            Ok(true) => break,
            Ok(false) => {}
            Err(message) => editor.dialog.text(STATUS, message),
        }
    }
    Ok(())
}

pub(super) fn main() {
    native::start();
    if let Err(message) = run() {
        native::alert(message);
    }
}
