"""Python 3.14, generates only synthetic packages in test-assets/fixtures."""
import sqlite3,json,zipfile,hashlib,base64,struct,zlib
from pathlib import Path
from compression import zstd
root=Path(__file__).resolve().parents[1]/'test-assets/fixtures'
root.mkdir(parents=True,exist_ok=True)
def var(n):
 return bytes([n]) if n<128 else bytes([128|(n&127)])+var(n>>7)
def field(k,s):
 if isinstance(s,str):s=s.encode()
 if isinstance(s,int):return var(k*8)+var(s)
 return var(k*8+2)+var(len(s))+s
def chunk(k,v):
 return struct.pack('>I',len(v))+k+v+struct.pack('>I',zlib.crc32(k+v))
png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',1,1,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(b'\0\x12\x54\x12'))+chunk(b'IEND',b'')
def make(name,total=1):
 modern=name in ('modern','bad-sha','zstd-bomb')
 db=sqlite3.connect(':memory:')
 db.executescript("""CREATE TABLE col(ver integer,decks text,models text);
 CREATE TABLE notes(id integer primary key,guid text,mid integer,tags text,flds text);
 CREATE TABLE cards(id integer primary key,nid integer,did integer,ord integer,type integer,queue integer,reps integer);
 CREATE TABLE decks(id integer primary key,name text);
 CREATE TABLE notetypes(id integer primary key,name text,config blob);
 CREATE TABLE fields(ntid integer,ord integer,name text,config blob);
 CREATE TABLE templates(ntid integer,ord integer,name text,config blob);""")
 cloze=name=='cloze'
 fields=['Text','Extra'] if cloze else ['Front','Back']
 faces=[('{{cloze:Text}}','{{cloze:Text}}<br>{{Extra}}')] if cloze else [('{{Front}}','{{FrontSide}}<hr>{{Back}}')]
 if name=='reverse':faces.append(('{{Back}}','{{Front}}'))
 if name=='ambiguous':faces=[('{{Front}}<div hidden>{{Back}}</div>','{{Back}}')]
 model=dict(type=int(cloze),flds=[dict(name=s,ord=i) for i,s in enumerate(fields)],tmpls=[dict(ord=i,qfmt=q,afmt=a) for i,(q,a) in enumerate(faces)])
 db.execute('insert into col values(?,?,?)',(18 if modern else 11,json.dumps({'2':{'name':'Study::Year'}}),json.dumps({'3':model})))
 db.execute("insert into decks values(2,'Study\x1fYear')")
 db.execute("insert into notetypes values(3,'basic',?)",(b'',))
 for i,s in enumerate(fields):db.execute("insert into fields values(3,?,?,?)",(i,s,b''))
 for i,(q,a) in enumerate(faces):db.execute("insert into templates values(3,?,'qa',?)",(i,field(1,q)+field(2,a)))
 for i in range(total):
  front=rf'题目 {i} \(a^2+b^2\) <img src="dot.png">'
  if cloze:front='The {{c1::Sun}} and {{c2::Moon::hint}}'
  if name=='hidden':front='<p>题目</p><span style="display:none">答案</span>'
  guid='fixed' if name=='duplicate' else f'test-{i}'
  db.execute('insert into notes values(?,?,3,?,?)',(i+1,guid,' chapter::1 exam ',front+'\x1f'+('更新' if name=='changed' else 'Answer '+str(i))))
  for ord in range(2 if name in ('reverse','cloze') else 1):
   db.execute('insert into cards values(?,?,2,?,?,?,?)',(2*i+1+ord,i+1,ord,2 if modern else 0,2 if modern else 0,5 if modern else 0))
 db.commit()
 data=db.serialize()
 with zipfile.ZipFile(root/(name+'.apkg'),'w',compression=zipfile.ZIP_DEFLATED) as z:
  if modern:
   z.writestr('collection.anki2',b'wrong database')
   z.writestr('meta',field(1,3))
   z.writestr('collection.anki21b',zstd.compress(b'0'*1000000 if name=='zstd-bomb' else data))
   sha=b'\0'*20 if name=='bad-sha' else hashlib.sha1(png).digest()
   z.writestr('media',zstd.compress(field(1,field(1,'dot.png')+field(2,len(png))+field(3,sha))))
   z.writestr('0',zstd.compress(png))
  else:
   z.writestr('collection.anki21' if name=='reverse' else 'collection.anki2',data)
   if name=='missing':z.writestr('media',b'{}');return
   z.writestr('media',{'path':'{"0":"../dot.png"}','case':'{"0":"dot.png","1":"Dot.png"}','dup-key':'{"0":"x.png","0":"dot.png"}'}.get(name,'{"0":"dot.png"}'))
   if name=='case':z.writestr('1',png)
   if name=='link':
    info=zipfile.ZipInfo('0');info.create_system=3;info.external_attr=0o120777<<16;z.writestr(info,b'target')
   else:z.writestr('0',b'0'*1000000 if name=='bomb' else png)
   if name=='zip-slip':z.writestr('../escape',b'no')
   if name=='zip-dup':z.writestr('0',b'duplicate')
for n in ['basic','reverse','cloze','modern','bad-sha','hidden','ambiguous','missing','changed','path','case','link','dup-key','zip-dup','zip-slip','bomb','zstd-bomb']:make(n)
make('duplicate',2)
make('large',10000)
