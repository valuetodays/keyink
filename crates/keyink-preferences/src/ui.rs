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
const UNIQUE: u16 = 100;
const REMEMBER: u16 = 101;
const FIFTH: u16 = 102;
const CHINESE: u16 = 200;
const DOT: u16 = 201;
const SHIFT: u16 = 300;
const PERIOD: u16 = 301;
const SIZE: u16 = 400;
const DIRECTION: u16 = 401;

const PAGES: [(&str, &str, &str, u16); 4] = [
    (
        "输入",
        "input",
        "第五码用于处理已有候选的四码组合。语言记忆仅在应用进程内有效。",
        4,
    ),
    (
        "标点",
        "punctuation",
        "数字后使用半角点号，方便输入 3.14、版本号和 IP 地址。",
        2,
    ),
    (
        "快捷键",
        "shortcuts",
        "单按 Shift 会取消当前组合。切换标点请使用主键盘的句点键。",
        2,
    ),
    (
        "候选窗",
        "candidate",
        "每页最多显示 9 项。可按对应数字键选词。",
        4,
    ),
];
const INVALID: &str = "无法读取配置，请检查 settings.json。原文件已保留。";
const FAILED: &str = "无法创建设置窗口。";
type Result<T> = std::result::Result<T, &'static str>;

struct Editor<'a> {
    dialog: Dialog,
    path: &'a Path,
    original: Settings,
}

impl<'a> Editor<'a> {
    fn open(path: &'a Path) -> Result<Self> {
        let original = Settings::load(path).map_err(|_| INVALID)?;
        let dialog = Dialog::new().ok_or(FAILED)?;
        for (name, _, _, _) in PAGES {
            if !dialog.add(MENU, name) {
                return Err(FAILED);
            }
        }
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
        let editor = Self {
            dialog,
            path,
            original,
        };
        editor.set(MENU, 0);
        editor.page()?;
        editor.populate(original);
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

    fn page(&self) -> Result<()> {
        let selected = self.get(MENU);
        let (name, key, description, _) = PAGES.get(selected).ok_or(FAILED)?;
        self.dialog.text(TITLE, &format!("{name}    /    {key}"));
        self.dialog.text(HINT, description);
        for (i, (_, _, _, count)) in PAGES.iter().enumerate() {
            let first = (i as u16 + 1) * 100;
            for id in first..first + count {
                self.dialog.visible(id, i == selected);
            }
        }
        Ok(())
    }

    fn populate(&self, s: Settings) {
        self.set(UNIQUE, s.auto_commit_unique.into());
        self.set(REMEMBER, s.remember_language_per_app.into());
        self.set(CHINESE, s.chinese_punctuation.into());
        self.set(DOT, s.ascii_dot_after_digit.into());
        self.set(SHIFT, s.shift_toggle.into());
        self.set(PERIOD, s.ctrl_period.into());
        self.set(SIZE, usize::from(s.page_size - 1));
        self.set(DIRECTION, (s.orientation == Orientation::Vertical).into());
        let fifth = match s.fifth_key {
            FifthKey::Visible => 0,
            FifthKey::First => 1,
            FifthKey::Wait => 2,
        };
        self.set(FIFTH, fifth);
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
            RESET => {
                self.populate(Settings::default());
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
            _ => {}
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
