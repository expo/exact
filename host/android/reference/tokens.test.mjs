import { expect, test } from 'bun:test';
import { metrics } from '../../../kernel/tables/schema.json';
import { rows } from './rows.json';
import { check, materialWeight, parseObjects } from './tokens.mjs';

test('only a whole font weight constant supplies a Material weight', () => {
  expect(materialWeight('FontWeight.Normal')).toBe(400);
  expect(materialWeight('FontWeight.Medium')).toBe(500);
  expect(materialWeight('FontWeight.Bold')).toBe(700);
  expect(materialWeight('FontWeight(FontWeight.Medium.weight + 100)')).toBeUndefined();
});

test.each([
  ['grouped-row-inset', 'ListItemStartPadding'],
  ['grouped-row-padding-end', 'ListItemEndPadding'],
])('%s has a Material cell traced to %s', (metric, name) => {
  expect(metrics.find(([key]) => key === metric)?.[6]).toBe(16);
  expect(rows[metric]).toEqual({ source: 'ListItem.kt', name });
});

test('Material token declarations discard line comments before resolving references', () => {
  const objects = parseObjects(`internal object TypeScaleTokens {
    val TitleSmallWeight = TypefaceTokens.WeightMedium // TODO: update this weight
    // A comment before the next declaration belongs to neither value.
    val TitleMediumWeight =
        TypefaceTokens.WeightMedium // Repeated in the generated source.
    val TitleLargeWeight = FontWeight.Normal
}
`);
  expect(objects.TypeScaleTokens).toEqual({
    TitleSmallWeight: 'TypefaceTokens.WeightMedium',
    TitleMediumWeight: 'TypefaceTokens.WeightMedium',
    TitleLargeWeight: 'FontWeight.Normal',
  });
});

test('Material 3 1.5 inline getter tokens and value-class key objects parse and resolve', () => {
  const objects = parseObjects(`internal object FilledTextFieldTokens {
    inline val ContainerShape: ShapeToken
        get() = ShapeKeyTokens.CornerExtraSmallTop

    const val DisabledActiveIndicatorOpacity = 0.38f

    inline val ActiveIndicatorHeight: androidx.compose.ui.unit.Dp
        get() = 1.0.dp
}
internal object ShapeKeyTokens {
    val CornerExtraSmallTop = ShapeToken(5)
}
internal object ShapeTokens {
    val CornerExtraSmallTop =
        RoundedCornerShape(
            topStart = 4.0.dp,
            topEnd = 4.0.dp,
            bottomEnd = 0.0.dp,
            bottomStart = 0.0.dp,
        )
}
internal class TypographyTokens(val fontFamily: FontFamily? = null) {
    val BodyLarge: TextStyle
        inline get() = DefaultTextStyle.copy(fontSize = TypeScaleTokens.BodyLargeSize)
}
`);
  expect(objects.FilledTextFieldTokens).toEqual({
    ContainerShape: 'ShapeKeyTokens.CornerExtraSmallTop',
    DisabledActiveIndicatorOpacity: '0.38f',
    ActiveIndicatorHeight: '1.0.dp',
  });
  expect(objects.TypographyTokens).toEqual({
    BodyLarge: 'DefaultTextStyle.copy(fontSize = TypeScaleTokens.BodyLargeSize)',
  });
  const logs = [];
  const log = console.log;
  console.log = (line) => { if (line.includes('field-corner:')) logs.push(line); };
  try {
    check({ files: {}, objects });
  } finally {
    console.log = log;
  }
  expect(logs).toEqual(['  ok field-corner: schema 4, source 4   FilledTextFieldTokens.ContainerShape']);
});

test('Material 3 1.5 getter-backed source constants resolve directly and in expressions', () => {
  const files = {
    'AppBar.kt': `private val TopAppBarHorizontalPadding\n    get() = 4.dp\n\nprivate val TopAppBarTitleInset = 16.dp - TopAppBarHorizontalPadding\n`,
    'NavigationBar.kt': `internal val NavigationBarItemHorizontalPadding: Dp\n    get() = 8.dp\n`,
  };
  const logs = [];
  const log = console.log;
  console.log = (line) => {
    if (line.includes('top-edge:') || line.includes('top-title-inset:') || line.includes('nav-item-gap:')) logs.push(line);
  };
  try {
    check({ files, objects: {} });
  } finally {
    console.log = log;
  }
  expect(logs).toEqual([
    '  ok nav-item-gap: schema 8, source 8   NavigationBar.kt NavigationBarItemHorizontalPadding',
    '  ok top-edge: schema 4, source 4   AppBar.kt TopAppBarHorizontalPadding',
    '  ok top-title-inset: schema 12, source 12   AppBar.kt TopAppBarTitleInset',
  ]);
});

test.each([
  ['16.sp', '{"sp":16}'],
  ['TypefaceTokens.MissingWeight', '{"ref":"TypefaceTokens.MissingWeight"}'],
  ['450', '450'],
  ['FontWeight.W900', 'FontWeight.W900'],
])('the Material audit reports the unrecognized weight %s', (expression, source) => {
  const objects = {
    TypeScaleTokens: { BodyLargeWeight: expression },
  };
  const logs = [];
  const log = console.log;
  console.log = (line) => { if (line.includes('body Weight:')) logs.push(line); };
  try {
    expect(check({ files: {}, objects })).toBe(false);
  } finally {
    console.log = log;
  }
  expect(logs).toEqual([`  DIFFERS body Weight: schema 400, source unrecognized ${source}   TypeScaleTokens.BodyLargeWeight`]);
});
