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
    let mut words = vec![0x840, 0x80c8, 0, 0, 0, 0, 0, 372, 216, 0, 0];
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
    add(10, LABEL, 0, [12, 11, 70, 14], "键墨  /  设置");
    add(MENU, 0x83, TAB | 0x800101, [12, 31, 73, 116], "");
    add(TITLE, LABEL, 0, [100, 11, 250, 15], "");
    add(
        UNIQUE,
        BUTTON,
        CHECK,
        [100, 33, 258, 15],
        "四码唯一候选自动上屏",
    );
    add(
        REMEMBER,
        BUTTON,
        CHECK,
        [100, 57, 258, 15],
        "按应用记忆中英文状态",
    );
    add(103, LABEL, 0, [100, 84, 69, 14], "第五码");
    add(FIFTH, 0x85, COMBO, [171, 81, 180, 86], "");
    add(
        CHINESE,
        BUTTON,
        CHECK,
        [100, 33, 258, 15],
        "中文模式默认使用中文标点",
    );
    add(DOT, BUTTON, CHECK, [100, 57, 258, 15], "数字后保留半角点号");
    add(
        SHIFT,
        BUTTON,
        CHECK,
        [100, 33, 258, 15],
        "单按 Shift 切换中英文",
    );
    add(
        PERIOD,
        BUTTON,
        CHECK,
        [100, 57, 258, 15],
        "Ctrl + 句点切换中英文标点",
    );
    add(402, LABEL, 0, [100, 36, 69, 14], "每页候选数");
    add(SIZE, 0x85, COMBO, [171, 33, 110, 146], "");
    add(403, LABEL, 0, [100, 62, 69, 14], "排列方向");
    add(DIRECTION, 0x85, COMBO, [171, 59, 110, 60], "");
    add(HINT, LABEL, 0, [100, 113, 253, 36], "");
    add(11, LABEL, 0x10, [12, 153, 348, 1], "");
    add(STATUS, LABEL, 0, [12, 161, 348, 16], "");
    add(RESET, BUTTON, TAB, [12, 183, 83, 22], "恢复默认值");
    add(CANCEL, BUTTON, TAB, [219, 183, 65, 22], "取消");
    add(SAVE, BUTTON, TAB | 1, [293, 183, 67, 22], "保存");
    words.push(0);
    words
        .chunks_exact(2)
        .map(|w| u32::from(w[0]) | (u32::from(w[1]) << 16))
        .collect()
}
