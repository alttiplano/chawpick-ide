use egui::Color32;

pub(super) struct Syntax {
    pub background: Color32,
    pub text: Color32,
    pub keyword: Color32,
    pub function: Color32,
    pub number: Color32,
    pub macro_name: Color32,
}

// Lynx NVIM and Light, limited to the tokens used in the appearance preview.
pub(super) const NIGHT_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0x0f, 0x10, 0x12),
    text: Color32::from_rgb(0xed, 0xee, 0xf0),
    keyword: Color32::from_rgb(0xde, 0x51, 0xa8),
    function: Color32::from_rgb(0x3b, 0x9e, 0xff),
    number: Color32::from_rgb(0xf5, 0xa6, 0x23),
    macro_name: Color32::from_rgb(0xb3, 0x6f, 0xe0),
};
pub(super) const DAY_CODE: Syntax = Syntax {
    background: Color32::from_rgb(0xf4, 0xf4, 0xf4),
    text: Color32::from_rgb(0x2d, 0x2d, 0x2d),
    keyword: Color32::from_rgb(0x7c, 0x3a, 0xed),
    function: Color32::from_rgb(0x25, 0x63, 0xeb),
    number: Color32::from_rgb(0x04, 0x64, 0x4f),
    macro_name: Color32::from_rgb(0x7c, 0x3a, 0xed),
};
