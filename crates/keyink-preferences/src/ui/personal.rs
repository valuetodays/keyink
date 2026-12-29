use super::*;
use keyink_dict::compiler::personal::Edit;
use keyink_dict::compiler::personal::storage::{Error, Revision, Store};

pub(super) const ACTIONS: [(&str, Edit); 6] = [
    ("添加自造", Edit::Add),
    ("撤回自造", Edit::Remove),
    ("置顶", Edit::Pin),
    ("取消置顶", Edit::Unpin),
    ("屏蔽", Edit::Hide),
    ("解除屏蔽", Edit::Show),
];

const READ: &str = "无法读取个人词库，请检查文件或备份。";
const INVALID_WORD: &str = "请输入 1 至 4 位编码和 1 至 256 个有效字符。";

struct Manager {
    dialog: Dialog,
    store: Store,
    revision: Revision,
    visible: Vec<(String, String)>,
}

impl Manager {
    fn open(root: &Path) -> Result<Self> {
        let store = Store::new(root);
        let mut manager = Self {
            dialog: Dialog::create(true).ok_or(FAILED)?,
            revision: store.read().map_err(|_| READ)?,
            store,
            visible: Vec::new(),
        };
        manager.list()?;
        Ok(manager)
    }

    fn list(&mut self) -> Result<()> {
        self.visible.clear();
        self.dialog.clear_menu();
        let query = self.dialog.raw(SEARCH).ok_or("搜索内容过长。")?;
        let query = query.to_ascii_lowercase();
        for (code, text, op) in self.revision.data().rules() {
            if !code.contains(&query) && !text.to_ascii_lowercase().contains(&query) {
                continue;
            }
            if self.visible.len() == 200 {
                self.dialog
                    .text(STATUS, "仅列出前 200 条，请缩小搜索范围。");
                return Ok(());
            }
            let kind = match op {
                Edit::Add => "自造",
                Edit::Pin => "置顶",
                Edit::Hide => "屏蔽",
                _ => return Err(READ),
            };
            if !self
                .dialog
                .add(MENU, &format!("{kind}    {code}    {text}"))
            {
                return Err(FAILED);
            }
            self.visible.push((code.to_owned(), text.to_owned()));
        }
        let count = self.visible.len();
        self.dialog
            .text(STATUS, &format!("匹配 {count} 条个人规则"));
        Ok(())
    }

    fn command(&mut self, id: u16) -> Result<()> {
        match id {
            SEARCH => return self.list(),
            CLEAR => {
                self.dialog.text(SEARCH, "");
                return self.list();
            }
            RELOAD => {
                self.revision = self.store.read().map_err(|_| READ)?;
                return self.list();
            }
            MENU => {
                let i = self.dialog.selection(MENU, None);
                if let Some((code, text)) = self.visible.get(i) {
                    self.dialog.text(CODE, code);
                    self.dialog.text(WORD, text);
                }
                return Ok(());
            }
            _ => {}
        }
        let Some(index) = id.checked_sub(FIRST_EDIT) else {
            return Ok(());
        };
        let Some(&(_, op)) = ACTIONS.get(usize::from(index)) else {
            return Ok(());
        };
        let code = self.dialog.raw(CODE).ok_or(INVALID_WORD)?;
        let code = code.trim().to_ascii_lowercase();
        let text = self.dialog.raw(WORD).ok_or(INVALID_WORD)?;
        let old = self.revision.number();
        let result = self.store.edit_checked(Some(old), &code, &text, op);
        let number = result.map_err(|error| match error {
            Error::Invalid => INVALID_WORD,
            Error::Conflict => "词库已在其他窗口修改，请刷新后重试。",
            Error::Busy => "词库正忙，请稍后重试。",
            _ => "保存失败，请检查词库和文件权限。",
        })?;
        self.revision = self.store.read().map_err(|_| READ)?;
        self.list()?;
        let message = match number == old {
            true => "规则没有变化。",
            false => "已保存。新组合将在词库更新后使用新规则。",
        };
        self.dialog.text(STATUS, message);
        Ok(())
    }
}

pub(super) fn run(root: &Path) -> Result<()> {
    let mut manager = Manager::open(root)?;
    manager.dialog.show();
    while let Some(id) = manager.dialog.next() {
        if id == CANCEL {
            break;
        }
        if let Err(message) = manager.command(id) {
            manager.dialog.text(STATUS, message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn hidden_editor_round_trip_and_conflict() {
        let root = std::env::temp_dir().join(format!("keyink-manager-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut ui = Manager::open(&root).unwrap();
        assert!(!root.join("personal.v1").exists());
        ui.dialog.text(CODE, "Q");
        ui.dialog.text(WORD, " KeyInk ");
        ui.command(FIRST_EDIT).unwrap();
        ui.dialog.text(SEARCH, "ink");
        ui.command(SEARCH).unwrap();
        assert_eq!(ui.visible.len(), 1);
        ui.dialog.selection(MENU, Some(0));
        ui.command(MENU).unwrap();
        assert_eq!(ui.dialog.raw(WORD).unwrap(), " KeyInk ");
        for offset in [2, 4, 5, 3, 1] {
            ui.command(FIRST_EDIT + offset).unwrap();
        }
        assert_eq!(ui.revision.number(), 6);
        assert!(ui.visible.is_empty());
        ui.dialog.text(WORD, &"𡎚".repeat(257));
        assert_eq!(ui.command(FIRST_EDIT), Err(INVALID_WORD));
        ui.dialog.text(WORD, &"𡎚".repeat(256));
        ui.command(FIRST_EDIT).unwrap();
        let other = Store::new(&root);
        other.edit("a", "甲", Edit::Add).unwrap();
        assert!(ui.command(FIRST_EDIT + 1).is_err());
        ui.command(RELOAD).unwrap();
        ui.command(CLEAR).unwrap();
        assert_eq!(ui.visible.len(), 2);
        assert_eq!(ui.visible[1].1, "𡎚".repeat(256));
        ui.command(FIRST_EDIT + 1).unwrap();
        assert_eq!(other.read().unwrap().data().rules().count(), 1);
        drop(ui);
        fs::remove_dir_all(root).unwrap();
    }
}
