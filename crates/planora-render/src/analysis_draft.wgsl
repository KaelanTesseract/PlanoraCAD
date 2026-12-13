// Fragment-Shader der Gruppe Entformschräge (Stufe 5), hinter `draft.wgsl` und
// `analysis.wgsl` (`analysis::analysis_group_source`).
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
    let a = draft_pixel(input.face, input.uv, input.world, n, input.normal, uv_dx, uv_dy, w_dx, w_dy, p);
    let rgb = analysed_rgb(a, shaded, n, input.world, p);
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}
