#!/usr/bin/env bash
# bash build.sh - replaces every Narrow and Skinny font and Exterm. PYTHON names the interpreter.
# Narrow is blended from the fonts of the normal width, so build those first.
set -eu
cd "$(dirname "$0")"; fonts=$(cd ../.. && pwd)
export PYTHONDONTWRITEBYTECODE=1 PYTHONHASHSEED=0   # the order of sets decides ties when spacing is grouped
py=${PYTHON:-python3}; p=narrow/parents
mkdir -p $p narrow/build build/weights

# The Skinny drawings.
printf '%s\n' sans extra serif mono exterm/regular exterm/narrow exterm/skinny | xargs -P4 -I{} sh -c "cd {} && $py source/build.py >build.log 2>&1 || { cat build.log; exit 255; }"

# The two ends of every blend.
for s in Regular Medium SemiBold Bold Italic MediumItalic SemiBoldItalic BoldItalic; do
  cp "$fonts/explain-sans/ExplainSans-$s.ttf" $p/Sans${s#Regular}.ttf
  cp "$fonts/exeter/Exeter-$s.ttf" $p/Exeter${s#Regular}.ttf
done
cp "$fonts/extra/Extra-Regular.ttf" $p/Extra.ttf; cp extra/font.ttf $p/ExtraSkinny.ttf
cp "$fonts/exchequer-mono/ExchequerMono-Regular.ttf" $p/Mono.ttf; cp "$fonts/exchequer-mono/ExchequerMono-Bold.ttf" $p/MonoBold.ttf
for f in font: bold:Bold italic:Italic bold-italic:BoldItalic; do
  cp sans/${f%%:*}.ttf $p/SansSkinny${f##*:}.ttf; cp serif/${f%%:*}.ttf $p/ExeterSkinny${f##*:}.ttf
done
cp mono/font.ttf $p/MonoSkinny.ttf; cp mono/bold.ttf $p/MonoSkinnyBold.ttf

# Medium, SemiBold and the variable fonts of Skinny.
(cd narrow; $py regroup.py 12 parents/ExeterSkinny.ttf parents/ExeterSkinnyBold.ttf & $py regroup.py 12 parents/ExeterSkinnyItalic.ttf parents/ExeterSkinnyBoldItalic.ttf & wait)
$py weights.py "Explain Sans Skinny" $p/SansSkinny.ttf $p/SansSkinnyBold.ttf build/weights &
$py weights.py "Explain Sans Skinny" $p/SansSkinnyItalic.ttf $p/SansSkinnyBoldItalic.ttf build/weights italic &
$py weights.py "Exeter Skinny" $p/ExeterSkinny.ttf $p/ExeterSkinnyBold.ttf build/weights &
$py weights.py "Exeter Skinny" $p/ExeterSkinnyItalic.ttf $p/ExeterSkinnyBoldItalic.ttf build/weights italic &
$py weights.py "Exchequer Mono Skinny" $p/MonoSkinny.ttf $p/MonoSkinnyBold.ttf build/weights &
wait
for s in Medium SemiBold MediumItalic SemiBoldItalic; do
  cp build/weights/ExplainSansSkinny-$s.ttf $p/SansSkinny$s.ttf; cp build/weights/ExeterSkinny-$s.ttf $p/ExeterSkinny$s.ttf
done

# Narrow lies halfway between the normal width and Skinny.
cd narrow
for f in Exeter Sans; do for s in '' Italic Bold BoldItalic Medium MediumItalic SemiBold SemiBoldItalic; do
  echo "$f$s $f$s ${f}Skinny$s$([ $f = Sans ] && echo ' g')"
done; done | cat - <(printf '%s\n' 'Extra Extra ExtraSkinny' 'Mono Mono MonoSkinny' 'MonoBold MonoBold MonoSkinnyBold') | xargs -P4 -L1 $py one.py
$py patch.py; $py mono.py; cd ..
$py finish.py; $py finish_exterm.py
