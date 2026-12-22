//! Each released SMALL profile includes the features of all earlier profiles.
//! Keep this order in sync with the hardware release history.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum SmallProfile {
    Disabled,
    Display,
    Panel,
    Surface,
    Performance,
    Velocity,
    Controls,
    Refresh,
    Stream,
    Dma,
}

impl SmallProfile {
    pub(crate) fn parse(selector: Option<&str>) -> Option<Self> {
        Some(match selector {
            None | Some("" | "0") => Self::Disabled,
            Some("1") => Self::Display,
            Some("panel") => Self::Panel,
            Some("surface") => Self::Surface,
            Some("performance") => Self::Performance,
            Some("velocity") => Self::Velocity,
            Some("controls") => Self::Controls,
            Some("refresh") => Self::Refresh,
            Some("stream") => Self::Stream,
            Some("dma") => Self::Dma,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_enable_features_in_order_and_reject_unknown_builds() {
        let mut previous = SmallProfile::parse(None).unwrap();
        assert_eq!(previous, SmallProfile::Disabled);
        for selector in [
            "1",
            "panel",
            "surface",
            "performance",
            "velocity",
            "controls",
            "refresh",
            "stream",
            "dma",
        ] {
            let current = SmallProfile::parse(Some(selector)).unwrap();
            assert!(current > previous);
            previous = current;
        }
        assert_eq!(SmallProfile::parse(Some("unknown")), None);
    }
}
