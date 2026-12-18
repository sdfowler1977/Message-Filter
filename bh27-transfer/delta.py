import sys, lzma, struct
old=open(sys.argv[1],'rb').read(); new=open(sys.argv[2],'rb').read()
B=1024
idx={}
for i in range(0,len(old)-B+1,256):
    idx.setdefault(old[i:i+B],i)
ops=[]; lit=bytearray(); p=0
def flush():
    global lit
    if lit: ops.append((0,len(lit),bytes(lit))); lit=bytearray()
while p < len(new):
    h=new[p:p+B]
    if len(h)==B and h in idx:
        flush(); o=idx[h]; n=B
        while p+n < len(new) and o+n < len(old) and new[p+n]==old[o+n]: n+=1
        ops.append((1,o,n)); p+=n
    else:
        lit.append(new[p]); p+=1
flush()
blob=bytearray()
for op in ops:
    blob += (b'L'+struct.pack('<I',op[1])+op[2]) if op[0]==0 else (b'C'+struct.pack('<II',op[1],op[2]))
blob+=b'E'
open(sys.argv[3],'wb').write(lzma.compress(bytes(blob),preset=9))
