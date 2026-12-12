use clap::ValueEnum;

/// All supported Rectangle window actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ValueEnum)]
#[repr(usize)]
pub(crate) enum WindowAction {
    LeftHalf = 1,
    RightHalf = 2,
    TopHalf = 3,
    BottomHalf = 4,
    TopLeft = 5,
    TopRight = 6,
    BottomLeft = 7,
    BottomRight = 8,
    FirstThird = 9,
    CenterThird = 10,
    LastThird = 11,
    FirstTwoThirds = 12,
    LastTwoThirds = 13,
    Maximize = 14,
    Center = 15,
    Restore = 16,
    Larger = 17,
    Smaller = 18,
    NextDisplay = 19,
    PrevDisplay = 20,
}

impl WindowAction {
    pub(crate) fn from_id(id: usize) -> Option<Self> {
        match id {
            1 => Some(Self::LeftHalf),
            2 => Some(Self::RightHalf),
            3 => Some(Self::TopHalf),
            4 => Some(Self::BottomHalf),
            5 => Some(Self::TopLeft),
            6 => Some(Self::TopRight),
            7 => Some(Self::BottomLeft),
            8 => Some(Self::BottomRight),
            9 => Some(Self::FirstThird),
            10 => Some(Self::CenterThird),
            11 => Some(Self::LastThird),
            12 => Some(Self::FirstTwoThirds),
            13 => Some(Self::LastTwoThirds),
            14 => Some(Self::Maximize),
            15 => Some(Self::Center),
            16 => Some(Self::Restore),
            17 => Some(Self::Larger),
            18 => Some(Self::Smaller),
            19 => Some(Self::NextDisplay),
            20 => Some(Self::PrevDisplay),
            _ => None,
        }
    }

    pub(crate) fn id(self) -> usize {
        self as usize
    }
}
