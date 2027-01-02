import sys,io,zipfile,urllib.request,os
U='https://files.pythonhosted.org/packages/81/3e/4f29232196fccb68250be22387de241dd7a0320495c091d30ba0a15c44f6/itur-0.5.0-py3-none-any.whl'
class F(io.RawIOBase):
    def __init__(s): s.p=0; s.n=188466273
    def seekable(s): return True
    def readable(s): return True
    def seek(s,o,w=0): s.p=o if w==0 else s.p+o if w==1 else s.n+o; return s.p
    def tell(s): return s.p
    def readinto(s,b):
        e=min(s.n,s.p+len(b)); 
        if e<=s.p: return 0
        d=urllib.request.urlopen(urllib.request.Request(U,headers={'Range':f'bytes={s.p}-{e-1}'})).read(); b[:len(d)]=d; s.p+=len(d); return len(d)
z=zipfile.ZipFile(io.BufferedReader(F(),1<<20))
for i in z.infolist():
    if '/836/' in i.filename or len(sys.argv)<2 and '/1510/' in i.filename:
        print(i.filename,i.file_size)
        if len(sys.argv)>1 and any(k in i.filename for k in sys.argv[1:]):
            open('data/p836/'+os.path.basename(i.filename),'wb').write(z.read(i))
