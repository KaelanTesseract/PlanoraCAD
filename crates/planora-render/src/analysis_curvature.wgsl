// Fragment-Shader der Gruppe Krümmung (Stufen 1–4: Gauß, Minimum, Maximum, Minimalradius),
// hinter `curvature.wgsl` und `analysis.wgsl` (`analysis::analysis_group_source`). Die vier
// Arten teilen sich eine Pipeline, `curvature_rgb` verzweigt nach `p.mode.x` (getrennt kostete
// jede Art kalt über 30 s, TP 10 Rest Task 3). Unbekannte Stufen zeichnet diese Gruppe grau.
@fragment
fn fs_analysis(input: AnalysisOut) -> @location(0) vec4<f32> {
    let p = params[input.slot];
    let n = face_normal(input.face, input.uv, input.world, input.normal);
    // Ableitungen vor `discard` und außerhalb von Verzweigungen über Pixelwerte.
    let uv_dx = dpdx(input.uv);
    let uv_dy = dpdy(input.uv);
    let w_dx = dpdx(input.world);
    let w_dy = dpdy(input.world);
    if clipped(input.world) {
        discard;
    }
    let shaded = lit(input.color.rgb, input.gloss, n, input.world);
    var a = CURVATURE_GREY;
    if p.mode.x < 4.5 {
        a = curvature_pixel(input.face, input.uv, input.world, uv_dx, uv_dy, w_dx, w_dy, p);
    }
    let rgb = analysed_rgb(a, shaded, n, input.world, p);
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}
