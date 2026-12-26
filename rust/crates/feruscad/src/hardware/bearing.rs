//! Ball bearings by their numbers

use feruscad_units::Length;

use super::fastener::lathe;
use crate::fault::{Fault, FaultCode, Result};
use crate::joints::BearingOptions;
use crate::solid::Solid;

macro_rules! bearings {
    ($($name:ident = $number:literal: $bore:literal, $outer:literal, $width:literal;)+) => {
        /// A deep groove ball bearing with the sizes of ISO 15
        ///
        /// It lies on the ground around the z axis
        ///
        /// ```
        /// use feruscad::{BallBearing, mm};
        ///
        /// let bearing = BallBearing::numbered("6001")?;
        /// assert_eq!(bearing.outer(), mm(28.0));
        /// # Ok::<(), feruscad::Fault>(())
        /// ```
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum BallBearing {
            $(
                #[doc = concat!("The bearing ", $number, ": ", $bore, " x ", $outer, " x ", $width, " mm")]
                $name,
            )+
        }

        impl BallBearing {
            /// All of them
            pub const ALL: &[Self] = &[$(Self::$name),+];

            /// The number that it is sold by
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$name => $number,)+
                }
            }

            /// The bore, the outer diameter and the width in mm
            fn row(self) -> [f64; 3] {
                match self {
                    $(Self::$name => [$bore, $outer, $width],)+
                }
            }
        }
    };
}

bearings! {
    B608 = "608": 8.0, 22.0, 7.0;
    B623 = "623": 3.0, 10.0, 4.0;
    B624 = "624": 4.0, 13.0, 5.0;
    B625 = "625": 5.0, 16.0, 5.0;
    B626 = "626": 6.0, 19.0, 6.0;
    B6000 = "6000": 10.0, 26.0, 8.0;
    B6001 = "6001": 12.0, 28.0, 8.0;
    B6002 = "6002": 15.0, 32.0, 9.0;
    B6003 = "6003": 17.0, 35.0, 10.0;
    B6004 = "6004": 20.0, 42.0, 12.0;
    B6800 = "6800": 10.0, 19.0, 5.0;
    B6801 = "6801": 12.0, 21.0, 5.0;
    B6802 = "6802": 15.0, 24.0, 5.0;
    B6803 = "6803": 17.0, 26.0, 5.0;
    B6804 = "6804": 20.0, 32.0, 7.0;
    B6805 = "6805": 25.0, 37.0, 7.0;
}

impl BallBearing {
    /// The bearing with this number
    pub fn numbered(number: &str) -> Result<Self> {
        let known = Self::ALL.iter().find(|own| own.as_str() == number);
        known.copied().ok_or_else(|| {
            let all: Vec<&str> = Self::ALL.iter().map(|own| own.as_str()).collect();
            let reason = "the table has no bearing with this number";
            Fault::new(FaultCode::NotFound, "ball bearing", reason).hint(format!(
                "use one of {}, or give the sizes of its data sheet to a bearing seat",
                all.join(", ")
            ))
        })
    }

    /// The diameter of the shaft
    pub fn bore(self) -> Length {
        Length::mm(self.row()[0])
    }

    /// The diameter of the outer ring
    pub fn outer(self) -> Length {
        Length::mm(self.row()[1])
    }

    /// How wide it is along the shaft
    pub fn width(self) -> Length {
        Length::mm(self.row()[2])
    }

    /// Its sizes for a seat, with the usual walls
    pub fn options(self) -> BearingOptions {
        BearingOptions::new(self.bore(), self.outer(), self.width())
    }

    /// The bearing as one body with both rings. The shield between them lies a little lower, as only
    /// the rings may touch something
    pub fn solid(self) -> Result<Solid> {
        let [bore, outer, width] = self.row();
        let (inside, outside) = (bore / 2.0, outer / 2.0);
        let ring = (outside - inside) / 4.0;
        let low = width / 20.0;
        lathe(&[
            (inside, 0.0),
            (inside + ring, 0.0),
            (inside + ring, low),
            (outside - ring, low),
            (outside - ring, 0.0),
            (outside, 0.0),
            (outside, width),
            (outside - ring, width),
            (outside - ring, width - low),
            (inside + ring, width - low),
            (inside + ring, width),
            (inside, width),
        ])
    }
}
