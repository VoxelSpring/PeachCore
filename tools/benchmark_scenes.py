"""Generate bounded editor fixtures and measure the actual renderer on the runner."""
import json
import subprocess
from pathlib import Path


def main():
    root = Path('artifacts')
    root.mkdir(exist_ok=True)
    reports=[]
    for size,height in [(16,1),(64,1),(128,1),(256,1),(256,16)]:
        count=size*size*height
        blocks=[{'cell':[x,y,z],'block':1} for x in range(size) for z in range(size) if (x,z)!=(0,0) for y in range(height)]
        blocks.extend({'cell':[1,height+y,0],'block':1} for y in range(height))
        assert len(blocks)==count
        scene={'schema':'peach.scene/1','size':[size,size],'spawn':[0,0],'blocks':blocks}
        path=root/f'benchmark-{count}-scene.json'
        path.write_text(json.dumps(scene),encoding='utf-8')
        result=subprocess.run(['target/debug/peach.exe','benchmark',str(path),'32'],check=True,capture_output=True,text=True,encoding='utf-8')
        report=json.loads(result.stdout)
        assert report['static_uploads']==1 and report['edits']==4, report
        assert report['rebuilt_chunks']<=report['edits']*4, report
        assert report['wall_ms_p95']>=report['wall_ms_p50']>0
        assert report['resident_terrain_meshes']<=96
        reports.append(report)
        print(f"{count} blocks: p50={report['wall_ms_p50']:.2f} ms, p95={report['wall_ms_p95']:.2f} ms, edits={report['edits']}, chunks rebuilt={report['rebuilt_chunks']}")
    (root/'benchmarks.json').write_text(json.dumps(reports,indent=2),encoding='utf-8')


if __name__=='__main__':
    main()
