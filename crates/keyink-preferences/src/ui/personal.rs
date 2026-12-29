use super::*;
use keyink_dict::compiler::personal::Edit;
use keyink_dict::compiler::personal::storage::{Error, Revision, Store};
use keyink_dict::compiler::{Base, Choice};
use std::path::PathBuf;
use std::sync::Arc;

pub(super) const DERIVE: u16 = 24;
const BACKUPS: &str = "个人词库 (*.backup)\0*.backup";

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

#[cfg(all(test, not(debug_assertions)))]
mod scale;

struct Manager {
    #[cfg(test)]
    timing: (u128, u128),
    #[cfg(test)]
    reopen: bool,
    dialog: Dialog,
    root: PathBuf,
    base: Option<Arc<Base>>,
    choosing: bool,
    store: Store,
    revision: Revision,
    visible: Vec<(String, String)>,
}

impl Manager {
    fn open(root: &Path) -> Result<Self> {
        let store = Store::new(root);
        let mut manager = Self {
            #[cfg(test)]
            timing: (0, 0),
            #[cfg(test)]
            reopen: false,
            root: root.to_owned(),
            base: None,
            choosing: false,
            dialog: Dialog::create(true).ok_or(FAILED)?,
            revision: store.read().map_err(|_| READ)?,
            store,
            visible: Vec::new(),
        };
        manager.list()?;
        Ok(manager)
    }

    fn list(&mut self) -> Result<()> {
        self.choosing = false;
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

    fn backup(&self, path: &Path) -> Result<()> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("backup"))
        {
            return Err("请选择 .backup 文件。");
        }
        let current = self.store.read().map_err(|_| READ)?;
        if current.number() != self.revision.number() {
            return Err("词库已修改，请刷新后重试。");
        }
        current.save_new(path).map_err(|_| "请指定可写的新文件。")?;
        self.dialog.text(STATUS, "已备份明文词库，请妥善保管。");
        Ok(())
    }

    fn restore(&mut self, path: &Path, confirm: impl FnOnce(&Dialog, &str) -> bool) -> Result<()> {
        let target = Revision::from_file(path).map_err(|_| "无法读取或校验备份。")?;
        let old = self.revision.number();
        let before = self.revision.data().rules().count();
        let after = target.data().rules().count();
        let prompt = format!(
            "用备份中的 {after} 条规则替换当前全部 {before} 条规则？\n\n恢复前将在 KeyInk\\backups 下保存当前明文词库。"
        );
        if !confirm(&self.dialog, &prompt) {
            return Ok(());
        }
        let bytes = target.export().map_err(|_| READ)?;
        let dir = self.root.join("backups");
        std::fs::create_dir_all(&dir).map_err(|_| "无法创建备份目录。")?;
        let mut index = 0u32;
        let checkpoint = loop {
            let path = dir.join(format!("before-{old}-{index}.backup"));
            if !path.try_exists().map_err(|_| READ)? {
                break path;
            }
            index = index.checked_add(1).ok_or(READ)?;
        };
        self.backup(&checkpoint)?;
        self.store
            .restore(old, &bytes)
            .map_err(|error| match error {
                Error::Conflict => "词库已修改，请刷新后重试。",
                _ => "未能恢复，已保留恢复前备份。",
            })?;
        self.revision = self.store.read().map_err(|_| READ)?;
        self.dialog.text(CODE, "");
        self.dialog.text(WORD, "");
        self.command(CLEAR)?;
        self.dialog.text(STATUS, "恢复成功，原词库已备份。");
        Ok(())
    }

    fn load_table(&mut self, path: &Path) -> Result<()> {
        self.list()?;
        self.base = Base::from_rime(path);
        if self.base.is_none() {
            return Err("无法解析码表，请选择 Rime 五笔 86 原表。");
        }
        self.dialog
            .text(STATUS, "已载入码表。输入词条后点击自动取码。");
        Ok(())
    }

    fn suggest(&mut self) -> Result<()> {
        let word = self.dialog.raw(WORD).ok_or(INVALID_WORD)?;
        let base = self.base.as_ref().ok_or("请先选择五笔 86 码表。")?;
        let choice = base.suggest(&word);
        self.list()?;
        match choice {
            Choice::Derived(code) => {
                self.dialog.text(CODE, &code);
                self.dialog.text(STATUS, "已填入编码，请核对后添加。");
            }
            Choice::Multiple(options) => {
                self.dialog.text(CODE, "");
                self.dialog.clear_menu();
                self.visible.clear();
                self.choosing = true;
                for code in options {
                    if !self.dialog.add(MENU, &code) {
                        return Err(FAILED);
                    }
                    self.visible.push((code, word.clone()));
                }
                self.dialog
                    .text(STATUS, "请选择编码，或点击刷新返回规则列表。");
            }
            Choice::TooMany => return Err("编码组合超过 64 种，请手工输入。"),
            _ => return Err("缺少取码信息，请手工输入编码。"),
        }
        Ok(())
    }

    fn command(&mut self, id: u16) -> Result<()> {
        match id {
            IMPORT | EXPORT => {
                if let Some(path) = self.dialog.pick(id == EXPORT, BACKUPS, "backup")? {
                    if id == EXPORT {
                        return self.backup(&path);
                    }
                    return self.restore(&path, Dialog::confirm_restore);
                }
                return Ok(());
            }
            OPEN => {
                let pattern = "Rime 五笔 86 (*.dict.yaml)\0*.dict.yaml";
                if let Some(path) = self.dialog.pick(false, pattern, "yaml")? {
                    return self.load_table(&path);
                }
                return Ok(());
            }
            DERIVE => return self.suggest(),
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
                    if self.choosing && self.dialog.raw(WORD).as_ref() != Some(text) {
                        self.list()?;
                        return Err("词条已变化，请重新取码。");
                    }
                    self.dialog.text(CODE, code);
                    self.dialog.text(WORD, text);
                    if self.choosing {
                        self.list()?;
                    }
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
        #[cfg(test)]
        let start = std::time::Instant::now();
        let result = self.store.edit_revision(Some(old), &code, &text, op);
        let revision = result.map_err(|error| match error {
            Error::Invalid => INVALID_WORD,
            Error::Conflict => "词库已在其他窗口修改，请刷新后重试。",
            Error::Busy => "词库正忙，请稍后重试。",
            _ => "保存失败，请检查词库和文件权限。",
        })?;
        #[cfg(test)]
        let saved = std::time::Instant::now();
        let number = revision.number();
        #[cfg(test)]
        let revision = if self.reopen {
            drop(revision);
            self.store.read().map_err(|_| READ)?
        } else {
            revision
        };
        self.revision = revision;
        #[cfg(test)]
        {
            let write = saved.duration_since(start).as_micros();
            self.timing = (write, saved.elapsed().as_micros());
        }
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
    fn backup_preview_cancel_restore_and_conflict() {
        let root = std::env::temp_dir().join(format!("keyink-copy-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("test.backup");
        let bad = root.join("bad.backup");
        let mut ui = Manager::open(&root).unwrap();
        ui.dialog.text(CODE, "a");
        ui.dialog.text(WORD, "甲");
        ui.command(FIRST_EDIT).unwrap();
        ui.backup(&path).unwrap();
        ui.command(FIRST_EDIT + 2).unwrap();
        assert!(ui.backup(&path).is_err());
        ui.restore(&path, |_, prompt| {
            assert!(prompt.contains("1 条") && prompt.contains("2 条"));
            false
        })
        .unwrap();
        assert!(!root.join("backups").exists());
        fs::write(&bad, b"invalid").unwrap();
        assert!(ui.restore(&bad, |_, _| true).is_err());
        assert_eq!(ui.store.read().unwrap().number(), 2);
        let other = Store::new(&root);
        let result = ui.restore(&path, |_, _| {
            other.edit("b", "乙", Edit::Add).unwrap();
            true
        });
        assert!(result.is_err());
        assert_eq!(other.read().unwrap().number(), 3);
        ui.command(RELOAD).unwrap();
        ui.restore(&path, |_, _| true).unwrap();
        assert_eq!(ui.visible.len(), 1);
        assert_eq!(ui.revision.number(), 4);
        let saved = root.join("backups/before-3-0.backup");
        let prior = Revision::from_file(&saved).unwrap();
        assert_eq!(prior.data().rules().count(), 3);
        drop(ui);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn suggest_without_saving_or_reusing_stale_choices() {
        let root = std::env::temp_dir().join(format!("keyink-codes-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("local.dict.yaml");
        let mut ui = Manager::open(&root).unwrap();
        let header = "---\ncolumns:\n- text\n- code\n- weight\n- stem\n...\n";
        let body = format!("{header}键\tqvfh\n墨\tlfff\n");
        fs::write(&path, &body).unwrap();
        ui.load_table(&path).unwrap();
        ui.dialog.text(WORD, "键墨");
        ui.command(DERIVE).unwrap();
        assert_eq!(ui.dialog.raw(CODE).unwrap(), "qvlf");
        fs::write(&path, format!("{body}键\taaab\n")).unwrap();
        ui.load_table(&path).unwrap();
        ui.command(DERIVE).unwrap();
        assert_eq!(ui.visible.len(), 2);
        assert_eq!(ui.dialog.raw(CODE).unwrap(), "");
        ui.dialog.selection(MENU, Some(0));
        ui.dialog.text(WORD, "甲乙");
        assert!(ui.command(MENU).is_err());
        assert!(ui.command(DERIVE).is_err());
        ui.dialog.text(WORD, "键墨");
        ui.command(DERIVE).unwrap();
        ui.dialog.selection(MENU, Some(1));
        ui.command(MENU).unwrap();
        assert_eq!(ui.dialog.raw(CODE).unwrap(), "qvlf");
        fs::write(&path, b"invalid").unwrap();
        assert!(ui.load_table(&path).is_err());
        assert!(ui.command(DERIVE).is_err());
        assert!(!root.join("personal.v1").exists());
        drop(ui);
        fs::remove_dir_all(root).unwrap();
    }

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
