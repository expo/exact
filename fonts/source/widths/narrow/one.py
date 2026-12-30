"""python3 one.py NAME WIDE SKINNY OWN - one blended font in build/, from two in parents/."""
import sys,time,blend
n,a,b=sys.argv[1:4]; own=sys.argv[4] if len(sys.argv)>4 else ''; t=time.time()
rep,size,c,g=blend.make(f'parents/{a}.ttf',f'parents/{b}.ttf',.5,f'build/{n}.ttf',n,own=own,more={'fi':{'SansBold':18,'Extra':9}[n]} if n in('SansBold','Extra') else {})
print(n,f'{c} characters, {g} glyphs, kerning classes {size}, {time.time()-t:.0f} s; {len(rep)} to look at:',rep[:60])
