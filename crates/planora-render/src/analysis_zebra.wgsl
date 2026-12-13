// Fragment-Shader der Gruppe Zebra (Stufe 0), hinter `stripes.wgsl` und `analysis.wgsl`
// (`analysis::analysis_group_source`): Streifen; Blickrichtung und Basis der Streifen kommen
// nur aus `params` (aktuelle oder fixierte Kamera). Darüber der Auswahlton.
@fragment
fn fs_analysis(input: AnalysisOut) -> @location(0) vec4<f32> {
    let p = params[input.slot];
    let n = face_normal(input.face, input.uv, input.world, input.normal);
    let r = stripe_reflect(input.world, n, p);
    let s = stripe_coordinate(r, p);
    // Alle Ableitungen hier: vor `discard` und außerhalb von Verzweigungen über Pixelwerte. Die
    // zweite Breite misst über die Naht von `atan2` hinweg (dort springt `s` um die
    // Wiederholungen), so entsteht an der Naht keine graue Zeile.
    let r_dx = dpdx(r);
    let r_dy = dpdy(r);
    let w = min(fwidth(s), fwidth(fract(s + 0.5)));
    if clipped(input.world) {
        discard;
    }
    let shaded = lit(input.color.rgb, input.gloss, n, input.world);
    let stripe = stripe_value(r, r_dx, r_dy, w, p);
    let rgb = mix(shaded, vec3<f32>(stripe), p.mode.w);
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}
