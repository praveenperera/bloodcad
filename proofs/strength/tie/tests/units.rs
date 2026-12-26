//! The units that a strength question goes through, beside exact whole numbers

use feruscad_units::{Force, Length, Pressure, Time, Typed};

#[test]
fn force_over_area_is_a_pressure_without_a_factor() {
    for count in [0.1, 1.0, 9.81, 45.0, 1e6] {
        assert_eq!(Force::newtons(count).stored(), count);
        assert_eq!(Pressure::mpa(count).stored(), count);
        assert_eq!(Length::mm(count).stored(), count);
    }
}

#[test]
fn every_whole_hour_of_ten_years_is_exact() {
    // so a test of 168 hours covers a week that is asked, and not one second more
    for hours in 1..=87_660u32 {
        let time = Time::minutes(f64::from(hours) * 60.0);
        assert_eq!(time.stored(), f64::from(hours) * 3600.0);
    }
    assert_eq!(
        Time::minutes(7.0 * 24.0 * 60.0),
        Time::minutes(168.0 * 60.0)
    );
    assert!(Time::minutes(168.0 * 60.0 + 1.0) > Time::minutes(168.0 * 60.0));
}
