pub fn wrap_angle(angle: f32) -> f32 {
    let mut angle = angle % (2.0 * std::f32::consts::PI);
    if angle >= std::f32::consts::PI {
        angle -= 2.0 * std::f32::consts::PI;
    }
    if angle < -std::f32::consts::PI {
        angle += 2.0 * std::f32::consts::PI;
    }
    angle
}

pub fn lerp_angle(start: f32, end: f32, t: f32) -> f32 {
    let diff = wrap_angle(end - start);
    wrap_angle(start + diff * t)
}
