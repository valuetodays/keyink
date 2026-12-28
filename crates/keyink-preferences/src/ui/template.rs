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

pub(super) fn build() -> Vec<u32> {
    // WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_CENTER | DS_SETFONT
    let mut words = vec![0x840, 0x80c8, 0, 0, 0, 0, 0, 450, 340, 0, 0];
    string(&mut words, "键墨输入法 · 设置");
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
    add(RESET, BUTTON, TAB, [200, 302, 83, 22], "全部重置");
    add(CANCEL, BUTTON, TAB, [306, 302, 62, 22], "取消");
    add(SAVE, BUTTON, TAB | 1, [376, 302, 62, 22], "保存");
    words.push(0);
    words
        .chunks_exact(2)
        .map(|w| u32::from(w[0]) | (u32::from(w[1]) << 16))
        .collect()
}
