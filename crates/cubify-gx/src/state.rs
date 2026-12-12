use cubify_formats::bmd::Material;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cull {
    None,
    Front,
    Back,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Compare {
    Never,
    Less,
    Equal,
    LessEqual,
    Greater,
    NotEqual,
    GreaterEqual,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Factor {
    Zero,
    One,
    OtherColor,
    InvOtherColor,
    SrcAlpha,
    InvSrcAlpha,
    DstAlpha,
    InvDstAlpha,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Blend {
    Off,
    Add { src: Factor, dst: Factor },
    ReverseSubtract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DrawState {
    pub cull: Cull,
    pub depth_test: Option<Compare>,
    pub depth_write: bool,
    pub blend: Blend,
    pub translucent: bool,
}

fn factor(v: u8) -> Factor {
    match v {
        0 => Factor::Zero,
        2 => Factor::OtherColor,
        3 => Factor::InvOtherColor,
        4 => Factor::SrcAlpha,
        5 => Factor::InvSrcAlpha,
        6 => Factor::DstAlpha,
        7 => Factor::InvDstAlpha,
        _ => Factor::One,
    }
}

fn compare(v: u8) -> Compare {
    match v {
        0 => Compare::Never,
        1 => Compare::Less,
        2 => Compare::Equal,
        3 => Compare::LessEqual,
        4 => Compare::Greater,
        5 => Compare::NotEqual,
        6 => Compare::GreaterEqual,
        _ => Compare::Always,
    }
}

pub fn draw_state(m: &Material) -> DrawState {
    let cull = match m.cull {
        0 => Cull::None,
        1 => Cull::Front,
        2 => Cull::Back,
        _ => Cull::All,
    };
    let [zen, zf, zup] = m.zmode;
    let blend = match m.blend[0] {
        1 => Blend::Add { src: factor(m.blend[1]), dst: factor(m.blend[2]) },
        3 => Blend::ReverseSubtract,
        _ => Blend::Off,
    };
    DrawState {
        cull,
        depth_test: if zen != 0 { Some(compare(zf)) } else { None },
        depth_write: zup != 0,
        blend,
        translucent: (m.flag & 3) == 0,
    }
}
