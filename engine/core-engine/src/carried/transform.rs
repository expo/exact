#[cfg(exact_box_transforms)]
pub(super) fn box_list(
    p: &exact_core_plan::paint::PaintInputs<'_>,
) -> Option<exact_core_plan::paint::BoxMatrix> {
    p.transform_list.map(|list| list.matrix).or_else(|| {
        p.animations
            .iter()
            .flat_map(|entries| entries.iter())
            .any(|a| !a.transforms.is_empty())
            .then_some(exact_core_plan::paint::BoxMatrix::Affine(
                [1., 0., 0., 1., 0., 0.].map(f32::to_bits),
            ))
    })
}

/// An identity transform still needs a row when it carries a presentation policy.
pub(in super::super) fn transform_row(
    node: u32,
    paint: Option<&exact_core_plan::paint::PaintInputs<'_>>,
    policy: exact_core_plan::presentation::Presentation,
) -> Option<exact_scene::Transform> {
    let [scale, scale_y] = paint
        .and_then(|p| p.scale)
        .filter(|factors| factors.iter().all(|n| n.is_finite()))
        .unwrap_or([1.0; 2]);
    let [mut tx, mut ty] = paint.and_then(|p| p.translate).unwrap_or_default();
    let mut policy = policy;
    if let Some(paint) = paint {
        // Keep the same policy and keys. The next change starts at the model
        // value reached during direct manipulation, including a reversal.
        if let Some(list) = paint.transition {
            list.apply(&mut policy);
        }
        if paint.skip_transition[0] {
            // Distinguish none from a zero-duration linear transition.
            let disabled = exact_scene::TransitionTiming {
                curve: u32::MAX,
                ..Default::default()
            };
            policy.timing = [disabled; 4];
            policy.background = disabled;
            policy.rotate = disabled;
        }
        if let Some(duration) = paint.layout_duration {
            policy.layout.duration = duration;
        }
        if paint.skip_transition[1] {
            policy.layout = Default::default();
        }
    }
    let [mut tx_pct, mut ty_pct] = paint.and_then(|p| p.translate_percent).unwrap_or_default();
    #[cfg(exact_box_transforms)]
    let list = paint.and_then(box_list);
    let pivot = paint.and_then(|p| p.scale_origin);
    #[cfg(exact_box_transforms)]
    let pivot = pivot.filter(|_| list.is_none());
    // Scaling around P with a centre-anchored layer adds (P - centre) * (1 - scale).
    #[cfg(exact_android_canvas)]
    if let Some(pivot) = pivot {
        // The canvas resolves percentages in the box that it shows, so only the scale moves the
        // row. It runs the offset on the clock of the scale.
        [tx, ty, tx_pct, ty_pct] = super::pivot_offset(pivot, [scale, scale_y]);
        policy.transitions &= !4;
        if policy.transitions & 1 != 0 {
            policy.transitions |= 4;
            policy.timing[2] = policy.timing[0];
        }
    }
    #[cfg(not(exact_android_canvas))]
    if let Some(pivot) = pivot {
        tx += pivot.at[0] * (1. - scale);
        if policy.transitions & 9 == 8 {
            // The new scale applies immediately, even to the first frame of a height transition.
            // Keep the part that depends on the displayed height separate from the fixed offset.
            ty += pivot.length[1] * (1. - scale_y);
            ty_pct += pivot.percent[1] * (1. - scale_y);
        } else {
            ty += pivot.at[1] * (1. - scale_y);
        }
        // Recomputing the pivot on resize is not a translate transition. The pivot follows the
        // clock of the scale or of the height.
        policy.transitions &= !4;
        if policy.transitions & 9 != 0 {
            policy.transitions |= 32;
        }
    }
    let tz = paint.and_then(|p| p.translate_z).unwrap_or(0.0);
    let [tx, ty, tx_pct, ty_pct, tz] =
        [tx, ty, tx_pct, ty_pct, tz].map(|v| if v.is_finite() { v } else { 0.0 });
    let ([axis_x, axis_y, axis_z], angle) = paint
        .and_then(|p| p.rotation)
        .map(exact_core_plan::paint::Rotation::transform)
        .unwrap_or(exact_core_plan::paint::IDENTITY_ROTATION);
    #[cfg(exact_box_transforms)]
    let has_list = list.is_some();
    #[cfg(not(exact_box_transforms))]
    let has_list = false;
    if [tx, ty, tx_pct, ty_pct, tz, angle] == [0.0; 6]
        && [scale, scale_y] == [1.0; 2]
        && !has_list
        && !policy.styled()
    {
        return None;
    }
    #[cfg_attr(not(exact_box_transforms), allow(unused_mut))]
    let mut row = exact_scene::Transform::new(
        node,
        tx,
        ty,
        tx_pct,
        ty_pct,
        tz,
        scale,
        scale_y,
        angle,
        axis_x,
        axis_y,
        axis_z,
        policy.continuous.into(),
        policy.touch,
        policy.transitions,
        policy.timing[0],
        policy.timing[1],
        policy.timing[2],
        policy.timing[3],
        policy.layout,
        policy.rotate,
        policy.background,
    );
    #[cfg(exact_box_transforms)]
    if let Some(matrix) = list {
        use exact_core_plan::paint::BoxMatrix;
        row.has_list = 1;
        match matrix {
            BoxMatrix::Affine(bits) => row.matrix = bits.map(f32::from_bits),
            #[cfg(exact_box_tilts)]
            BoxMatrix::Tilt {
                degrees,
                perspective,
            } => {
                row.matrix = [1., 0., 0., 1., 0., 0.];
                row.turn_y = f32::from_bits(degrees);
                row.perspective = f32::from_bits(perspective);
            }
        }
        [row.pivot_x, row.pivot_y] = paint.and_then(|p| p.scale_origin).unwrap_or_default().at;
    }
    Some(row)
}
