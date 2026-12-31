"""python3 mono.py - put the cell characters into the blended monospaced fonts."""
import cell; from fontTools.ttLib import TTFont
for w,s in(('Mono','MonoSkinny'),('MonoBold','MonoSkinnyBold')):
    f=TTFont(f'build/{w}.ttf'); print(w,cell.fit(f,TTFont(f'parents/{s}.ttf'),f['hmtx'][f.getBestCmap()[110]][0]),'cell characters'); f.save(f'build/{w}.ttf')
