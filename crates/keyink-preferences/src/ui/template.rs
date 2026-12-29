//! Standard DLGTEMPLATE, in dialog units. Each item starts on a DWORD boundary.
use super::*;

const TAB: u32 = 0x10000;
const BUTTON: u16 = 0x80;
const LABEL: u16 = 0x82;
const CHECK: u32 = TAB | 3;
const COMBO: u32 = TAB | 0x200003;

fn string(words: &mut Vec<u16>, value: &str) {
    words.extend(value.encode_utf16());
    words.push(0);
}

pub(super) fn build(personal: bool) -> Vec<u32> {
    // WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_CENTER | DS_SETFONT
    let mut words = vec![0x840, 0x80c8, 0, 0, 0, 0, 0, 450, 340, 0, 0];
    let title = match personal {
        true => "键墨输入法 · 用户词库",
        false => "键墨输入法 · 设置",
    };
    string(&mut words, title);
    words.push(10);
    string(&mut words, "Microsoft YaHei UI");
    let mut add = |id: u16, class: u16, flags: u32, rect: [u16; 4], text: &str| {
        words[4] += 1;
        if words.len() % 2 != 0 {
            words.push(0);
        }
        let style = flags | 0x50000000; // WS_CHILD | WS_VISIBLE
        words.extend([style as u16, (style >> 16) as u16, 0, 0]);
        words.extend(rect);
        words.extend([id, 0xffff, class]);
        string(&mut words, text);
        words.push(0);
    };
    if personal {
        add(10, LABEL, 0, [12, 13, 76, 14], "搜索个人规则");
        add(SEARCH, 0x81, TAB | 0x800080, [92, 10, 218, 18], "");
        add(CLEAR, BUTTON, TAB, [316, 9, 56, 20], "清空搜索");
        add(RELOAD, BUTTON, TAB, [378, 9, 60, 20], "刷新");
        add(MENU, 0x83, TAB | 0xa00101, [12, 36, 426, 138], "");
        add(11, LABEL, 0, [12, 182, 90, 14], "编码（a–y）");
        add(23, LABEL, 0, [114, 182, 310, 14], "词条（保留首尾空格）");
        add(CODE, 0x81, TAB | 0x800080, [12, 199, 93, 18], "");
        add(WORD, 0x81, TAB | 0x800080, [114, 199, 324, 18], "");
        for (index, &(label, _)) in personal::ACTIONS.iter().enumerate() {
            let i = index as u16;
            add(
                FIRST_EDIT + i,
                BUTTON,
                TAB,
                [12 + i * 72, 226, 66, 21],
                label,
            );
        }
        let tip = "操作立即保存。撤回自造不会删除基础词或取消置顶、屏蔽。";
        add(HINT, LABEL, 0, [12, 256, 426, 24], tip);
        add(STATUS, LABEL, 0, [12, 283, 426, 16], "");
        add(EXPORT, BUTTON, TAB, [12, 305, 68, 22], "备份…");
        add(IMPORT, BUTTON, TAB, [85, 305, 68, 22], "恢复…");
        add(OPEN, BUTTON, TAB, [168, 305, 86, 22], "选择码表…");
        add(
            personal::DERIVE,
            BUTTON,
            TAB,
            [259, 305, 70, 22],
            "自动取码",
        );
        add(CANCEL, BUTTON, TAB, [376, 305, 62, 22], "关闭");
        return finish(words);
    }
    add(10, LABEL, 0, [12, 13, 88, 14], "搜索设置");
    add(SEARCH, 0x81, TAB | 0x800080, [108, 10, 215, 18], "");
    add(CLEAR, BUTTON, TAB, [327, 9, 42, 20], "清空");
    add(MODIFIED, BUTTON, TAB, [374, 9, 64, 20], "已修改");
    add(MENU, 0x83, TAB | 0xa00101, [12, 39, 91, 228], "");
    add(TITLE, LABEL, 0, [116, 40, 320, 15], "");
    for &(id, name, _) in OPTIONS {
        let y = row(id);
        match id {
            SIZE | DIRECTION | FIFTH | FONT..=THEME | RADIUS..=PAD => {
                add(id + LABEL_OFFSET, LABEL, 0, [116, y + 3, 62, 14], name);
                add(id, 0x85, COMBO, [181, y, 142, 145], "");
            }
            BG..=ACCENT => {
                add(id + LABEL_OFFSET, LABEL, 0, [116, y + 3, 62, 14], name);
                add(id, 0x81, TAB | 0x800080, [181, y, 142, 18], "");
            }
            _ => add(id, BUTTON, CHECK, [116, y, 209, 17], name),
        }
        add(id + MARK, LABEL, 0, [328, y + 3, 55, 15], "");
        add(id + ONE, BUTTON, TAB, [388, y, 50, 18], "重置");
    }
    add(HINT, LABEL, 0, [116, 148, 320, 38], "");
    add(PREVIEW, LABEL, 0x02000000, [116, 187, 320, 74], "");
    add(11, LABEL, 0x10, [12, 265, 426, 1], "");
    add(STATUS, LABEL, 0, [12, 272, 426, 22], "");
    add(OPEN, BUTTON, TAB, [12, 302, 71, 22], "打开 JSON");
    add(IMPORT, BUTTON, TAB, [88, 302, 51, 22], "导入…");
    add(EXPORT, BUTTON, TAB, [144, 302, 51, 22], "导出…");
    add(RESET, BUTTON, TAB, [200, 302, 52, 22], "重置");
    add(PERSONAL, BUTTON, TAB, [256, 302, 60, 22], "用户词库");
    add(CANCEL, BUTTON, TAB, [322, 302, 48, 22], "取消");
    add(SAVE, BUTTON, TAB | 1, [376, 302, 62, 22], "保存");
    finish(words)
}

fn finish(mut words: Vec<u16>) -> Vec<u32> {
    words.push(0);
    words
        .chunks_exact(2)
        .map(|w| u32::from(w[0]) | (u32::from(w[1]) << 16))
        .collect()
}
