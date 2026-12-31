// SPDX-License-Identifier: AGPL-3.0-or-later
//! One store of heat with a sensor that trembles, and a system of order 2
//! found from its signals.

use kangal_twin::{find, Motion, Twin, Verdict};

/// Numbers that fall around 0 with a spread of 1, always the same.
struct Noise(u64);

impl Noise {
    fn even(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    fn next(&mut self) -> f64 {
        let (a, b) = (self.even(), self.even());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// 1000 J/K behind a resistance, 10 s a beat, over the room: `[T, R]`, or
/// `[T]` with 0.5 K/W.
struct Store {
    heat: f64,
}

impl Motion for Store {
    fn go(&mut self, x: &[f64]) -> Result<Vec<f64>, String> {
        let r = x.get(1).copied().unwrap_or(0.5);
        let keep = (-10.0 / (1000.0 * r)).exp();
        let mut out = x.to_vec();
        out[0] = keep * x[0] + r * (1.0 - keep) * self.heat;
        Ok(out)
    }

    fn seen(&mut self, x: &[f64]) -> Result<Vec<f64>, String> {
        Ok(vec![x[0]])
    }
}

#[test]
fn the_doubt_of_one_store_comes_to_its_known_end() {
    let mut twin = Twin::new(vec![0.0], &[1.0], &[0.1], &[0.5], vec![20.0]).unwrap();
    let mut m = Store { heat: 100.0 };
    for _ in 0..500 {
        twin.go(&mut m).unwrap();
        twin.correct(&mut m, &[Some(twin.x[0])]).unwrap();
    }
    assert!(
        (twin.doubt[0] - 0.041_735_239).abs() < 1e-8,
        "{}",
        twin.doubt[0]
    );
    twin.go(&mut m).unwrap();
    assert!((twin.doubt[0] - 0.050_098_777).abs() < 1e-8);
    let trust = twin.doubt[0] / (twin.doubt[0] + 0.25);
    assert!((trust - 0.166_940_958).abs() < 1e-8);
    // Without a value the doubt grows.
    let before = twin.doubt[0];
    twin.correct(&mut m, &[None]).unwrap();
    assert_eq!(twin.doubt[0], before);
}

#[test]
fn a_noisy_store_is_known_better_than_its_sensor_says() {
    let mut noise = Noise(0x9e37_79b9_7f4a_7c15);
    let mut twin = Twin::new(vec![0.0], &[1.0], &[0.1], &[0.5], vec![20.0]).unwrap();
    let mut m = Store { heat: 100.0 };
    let mut real = vec![0.0];
    let (mut off, mut off_sensor, count) = (0.0, 0.0, 20_000);
    for _ in 0..count {
        real = m.go(&real).unwrap();
        real[0] += 0.1 * noise.next();
        let z = real[0] + 0.5 * noise.next();
        twin.go(&mut m).unwrap();
        twin.correct(&mut m, &[Some(z)]).unwrap();
        off += (twin.x[0] - real[0]).powi(2);
        off_sensor += (z - real[0]).powi(2);
    }
    let [off, off_sensor] = [off, off_sensor].map(|v: f64| (v / f64::from(count)).sqrt());
    assert!((off / 0.2043 - 1.0).abs() < 0.05, "{off}");
    assert!((off_sensor / 0.5 - 1.0).abs() < 0.05, "{off_sensor}");
    assert!((twin.off(0) - 0.2043).abs() < 1e-3);
    assert!(twin.left_out < 20, "{}", twin.left_out);
}

/// `P = P Rm / (P + Rm)` and `+ Q` 50 times and to the end.
#[test]
fn a_constant_is_found_from_many_values() {
    struct Same;
    impl Motion for Same {
        fn go(&mut self, x: &[f64]) -> Result<Vec<f64>, String> {
            Ok(x.to_vec())
        }
        fn seen(&mut self, x: &[f64]) -> Result<Vec<f64>, String> {
            Ok(x.to_vec())
        }
    }
    let q = 1e-5f64.sqrt();
    let mut twin = Twin::new(vec![0.0], &[1.0], &[q], &[0.1], vec![1.0]).unwrap();
    for _ in 0..50 {
        twin.go(&mut Same).unwrap();
        twin.correct(&mut Same, &[Some(twin.x[0])]).unwrap();
    }
    assert!(
        (twin.doubt[0] - 3.392_11e-4).abs() < 1e-8,
        "{}",
        twin.doubt[0]
    );
    for _ in 0..500 {
        twin.go(&mut Same).unwrap();
        twin.correct(&mut Same, &[Some(twin.x[0])]).unwrap();
    }
    assert!(
        (twin.doubt[0] - 3.112_67e-4).abs() < 1e-8,
        "{}",
        twin.doubt[0]
    );
}

#[test]
fn a_hidden_resistance_comes_out_and_one_that_cannot_is_named() {
    let from = |r: f64| {
        Twin::new(
            vec![0.0, r],
            &[1.0, 0.3],
            &[0.01, 1e-4],
            &[0.05],
            vec![20.0, 0.3],
        )
    };
    let mut twin = from(0.3).unwrap();
    let mut m = Store { heat: 0.0 };
    let mut real = vec![0.0, 0.5];
    for k in 0..400 {
        m.heat = if (k / 100) % 2 == 0 { 100.0 } else { 0.0 };
        real = m.go(&real).unwrap();
        twin.go(&mut m).unwrap();
        twin.correct(&mut m, &[Some(real[0])]).unwrap();
    }
    assert!((twin.x[1] - 0.5).abs() < 1e-3, "{:?}", twin.x);
    assert_eq!(twin.unseen(), None);
    // Never warmer than the room: the resistance shows nowhere.
    let mut twin = from(0.3).unwrap();
    m.heat = 0.0;
    for _ in 0..200 {
        twin.go(&mut m).unwrap();
        twin.correct(&mut m, &[Some(0.0)]).unwrap();
    }
    assert_eq!(twin.unseen(), Some(1));
}

#[test]
fn another_machine_is_noticed() {
    let mut twin = Twin::new(vec![0.0], &[0.1], &[0.01], &[0.05], vec![20.0]).unwrap();
    let mut m = Store { heat: 0.0 };
    for _ in 0..12 {
        twin.go(&mut m).unwrap();
        twin.correct(&mut m, &[Some(30.0)]).unwrap();
    }
    assert_eq!((twin.verdict(), twin.left_out), (Verdict::Changed, 10));
    assert_eq!(twin.x[0], 0.0);
}

fn signals(noise_of: f64) -> (Vec<f64>, Vec<f64>) {
    let mut noise = Noise(0xd1b5_4a32_d192_ed03);
    let sign = |v: f64| if v < 0.5 { -1.0 } else { 1.0 };
    let u: Vec<f64> = (0..4000).map(|_| sign(noise.even())).collect();
    let mut y = vec![0.0; u.len()];
    for k in 2..u.len() {
        y[k] = 1.5 * y[k - 1] - 0.7 * y[k - 2] + u[k - 1] + 0.5 * u[k - 2];
    }
    y.iter_mut().for_each(|v| *v += noise_of * noise.next());
    (u, y)
}

/// The means that are taken off leave a little when the course is short: it
/// begins at rest and not at them.
#[test]
fn a_system_is_found_from_its_signals() {
    let (u, y) = signals(0.0);
    let own = find(&u, &y, None, 1).unwrap();
    assert_eq!(own.a.len(), 2);
    assert!(
        (own.a[0] + 1.5).abs() < 1e-3 && (own.a[1] - 0.7).abs() < 1e-3,
        "{own:?}"
    );
    assert!((own.b[0] - 1.0).abs() < 1e-2 && (own.b[1] - 0.5).abs() < 1e-2);
    assert!(own.fit > 99.0);
    let tau = -0.1 / 0.7f64.sqrt().ln();
    assert!((own.times(0.1)[0].unwrap() / tau - 1.0).abs() < 1e-2);

    let (u, y) = signals(1.0);
    let own = find(&u, &y, Some(2), 1).unwrap();
    assert!(
        (own.a[0] + 1.5).abs() < 0.1 && (own.a[1] - 0.7).abs() < 0.1,
        "{:?}",
        own.a
    );
    let still = vec![1.0; 200];
    assert!(find(&still, &still, Some(2), 1)
        .unwrap_err()
        .contains("quiet"));
}
