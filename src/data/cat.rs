#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Sleeping,
    Awake,
    Walking,
    Agitated,
}

pub fn state_cat(cpu: f32) -> State {
    if cpu < 15.0 {
        State::Sleeping
    } else if cpu < 40.0 {
        State::Awake
    } else if cpu < 70.0 {
        State::Walking
    } else {
        State::Agitated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeping_below_15() {
        assert!(matches!(state_cat(0.0), State::Sleeping));
        assert!(matches!(state_cat(14.9), State::Sleeping));
    }

    #[test]
    fn awake_between_15_and_40() {
        assert!(matches!(state_cat(15.0), State::Awake));
        assert!(matches!(state_cat(39.9), State::Awake));
    }

    #[test]
    fn walking_between_40_and_70() {
        assert!(matches!(state_cat(40.0), State::Walking));
        assert!(matches!(state_cat(69.9), State::Walking));
    }

    #[test]
    fn agitated_from_70_up() {
        assert!(matches!(state_cat(70.0), State::Agitated));
        assert!(matches!(state_cat(100.0), State::Agitated));
    }
}
