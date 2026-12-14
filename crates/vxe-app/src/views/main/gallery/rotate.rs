use image::RgbaImage;

// Filter premultiplied colours so transparent texels cannot add a black fringe.
pub(super) fn prepare(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        if alpha != 255 {
            for channel in &mut pixel.0[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
    }
}

pub(super) fn center(origin: (f32, f32), size: (f32, f32), angle: f32) -> (f32, f32) {
    let x = origin.0 + size.0 / 2. - 81.;
    let y = origin.1 + size.1 / 2. - 121.5;
    let (sin, cos) = angle.to_radians().sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    #[test]
    fn transparent_rgb_does_not_leak_into_filtered_edge() {
        let mut image = RgbaImage::from_raw(
            3,
            1,
            vec![255, 170, 32, 128, 200, 170, 20, 0, 54, 12, 18, 255],
        )
        .unwrap();
        prepare(&mut image);
        assert_eq!(
            image.as_raw(),
            &[128, 85, 16, 128, 0, 0, 0, 0, 54, 12, 18, 255]
        );
    }
    #[test]
    fn separate_text_rotates_about_the_card_not_the_label() {
        let c = center((91., 121.5), (20., 10.), 90.);
        assert!((c.0 + 5.).abs() < 0.001 && (c.1 - 20.).abs() < 0.001);
        assert_eq!(center((-12., -12.), (186., 267.), -20.), (0., 0.));
    }
}
