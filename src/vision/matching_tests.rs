use super::*;
use image::Rgb;

#[test]
#[ignore = "release microbenchmark, no display required"]
fn scan_cost() {
    let mut image = RgbImage::new(1280, 720);
    let mut tile = RgbImage::new(40, 40);
    let accent = Rgb([230, 130, 0]);
    tile.put_pixel(35, 38, accent);
    image.put_pixel(735, 438, accent);
    let tile = PreparedTemplate::new(tile);
    let mut times = Vec::new();
    for _ in 0..11 {
        let start = Instant::now();
        let hits = scan(&image, &tile, [0, 0, 1280, 720], 1.0, 8).unwrap();
        times.push(start.elapsed().as_micros());
        assert_eq!(hits, [(0, 400, 700)]);
    }
    times.sort_unstable();
    println!("median {} us", times[5]);
}

#[test]
fn matches_exhaustive_search() {
    for background in [true, false] {
        let mut scene = RgbImage::from_fn(29, 20, |x, y| {
            if background {
                Rgb([0; 3])
            } else {
                Rgb([(x * 19) as u8, (y * 37) as u8, (x * y) as u8])
            }
        });
        let mut tile = RgbImage::new(5, 4);
        tile.put_pixel(4, 3, Rgb([100, 50, 3]));
        for (x, y) in [(2, 3), (12, 10), (22, 15)] {
            image::imageops::replace(&mut scene, &tile, x, y);
        }
        for limit in [1, 3, 8] {
            for threshold in [0.0, 0.5, 0.99, 1.0] {
                let mut expected = Vec::new();
                for y in 3..=15 {
                    for x in 2..=22 {
                        let mut error = 0u64;
                        for (i, j, p) in tile.enumerate_pixels() {
                            let sample = scene.get_pixel(x + i, y + j);
                            for c in 0..3 {
                                error += u64::from(sample[c].abs_diff(p[c]));
                            }
                        }
                        if error as f64 <= (1.0 - threshold) * 60.0 * 255.0 + 1e-8 {
                            expected.push((error, y, x));
                        }
                    }
                }
                expected.sort_unstable();
                expected.truncate(limit + 1);
                assert_eq!(
                    scan(
                        &scene,
                        &PreparedTemplate::new(tile.clone()),
                        [2, 3, 25, 16],
                        threshold,
                        limit
                    )
                    .unwrap(),
                    expected
                );
            }
        }
    }
}
