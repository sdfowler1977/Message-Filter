import sys, lzma, struct, hashlib
old=open(sys.argv[1],'rb').read(); blob=lzma.decompress(open(sys.argv[2],'rb').read()); out=bytearray(); p=0
while True:
    t=blob[p:p+1]; p+=1
    if t==b'E': break
    if t==b'L':
        n=struct.unpack('<I',blob[p:p+4])[0]; p+=4; out+=blob[p:p+n]; p+=n
    elif t==b'C':
        o,n=struct.unpack('<II',blob[p:p+8]); p+=8; out+=old[o:o+n]
    else: raise SystemExit('bad delta')
open(sys.argv[3],'wb').write(out)
print(hashlib.sha256(out).hexdigest(), len(out))
