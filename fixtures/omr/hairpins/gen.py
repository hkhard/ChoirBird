# Self-authored test score: scale fragments, hairpins under bars, slurs over others.
import sys
def note(step,octv,typ='quarter',slur=None):
    s=f'<note><pitch><step>{step}</step><octave>{octv}</octave></pitch><duration>1</duration><type>{typ}</type>'
    if slur: s+=f'<notations><slur number="1" type="{slur}"/></notations>'
    return s+'</note>'
def wedge(t): return f'<direction placement="below"><direction-type><wedge type="{t}"/></direction-type></direction>'
seq="CDEFGABAGFEDCDEF"
ms=[]
for b in range(16):
    body=''
    kind=b%4  # 0: cresc bar, 1: dim bar, 2: slurred bar, 3: plain
    notes=[(seq[(b+i)%len(seq)], 4 if seq[(b+i)%len(seq)] in 'CDEFG' else 4) for i in range(4)]
    for i,(st,o) in enumerate(notes):
        if kind in (0,1) and i==0: body+=wedge('crescendo' if kind==0 else 'diminuendo')
        sl='start' if kind==2 and i==0 else 'stop' if kind==2 and i==3 else None
        body+=note(st,o+ (1 if b%2 else 0),slur=sl)
        if kind in (0,1) and i==3: body+=wedge('stop')
    attrs='<attributes><divisions>1</divisions><key><fifths>0</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>' if b==0 else ''
    ms.append(f'<measure number="{b+1}">{attrs}{body}</measure>')
print('<?xml version="1.0"?><score-partwise version="3.1"><part-list><score-part id="P1"><part-name></part-name></score-part></part-list><part id="P1">'+''.join(ms)+'</part></score-partwise>')
