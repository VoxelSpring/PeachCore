"""Exercise actual paging, edits, eviction and reopen through the public runtime."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


def main():
    artifacts = Path('artifacts')
    artifacts.mkdir(exist_ok=True)
    parent = Path(tempfile.mkdtemp(prefix='peach-world-'))
    try:
        result = subprocess.run(
            ['target/debug/peach.exe', 'world-benchmark', str(parent / 'pages')],
            capture_output=True, text=True, encoding='utf-8', timeout=600,
        )
        if result.returncode:
            raise RuntimeError(f'World workload failed: {result.stdout}\n{result.stderr}')
        report = json.loads(result.stdout)
        assert report['schema'] == 'peach.world-benchmark/1'
        assert report['status'] == 'passed'
        assert report['unique_generated_chunks'] == report['disk_pages'] == 4096
        assert report['unique_generated_blocks'] == 16_777_216
        assert report['edited_chunks'] == report['revisited_chunks'] == report['reopened_chunks_verified'] == 4096
        assert report['all_cells_verified'] and not report['saved_pages_regenerated']
        assert 0 < report['resident_peak'] <= report['resident_limit'] == 9
        assert report['pending_command_peak'] <= report['pending_command_limit'] == 16
        assert report['pending_mesh_peak'] <= report['pending_mesh_limit'] == 9
        assert 0 < report['mesh_delivery_peak'] <= report['mesh_delivery_limit'] == 2
        assert report['delivered_meshes'] > 0 and report['disk_bytes'] == 4096 * 8216
        assert report['negative_coordinates_verified'] and not report['display_fps_measured']
        assert report['total_ms'] > 0 and report['settle_ms_p95'] >= 0
        revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip()
        assert report['commit'] == revision
        meshing = json.loads((artifacts / 'voxel-meshing.json').read_text(encoding='utf-8'))
        assert meshing['schema'] == 'peach.voxel-meshing/1' and meshing['commit'] == revision
        assert meshing['faces_identical'] and len(meshing['cases']) == 4
        assert meshing['mode'] == 'paired-cpu-reference'
        assert meshing['profile'] == 'release'
        for case in meshing['cases']:
            assert case['reference_ms'] > 0 and case['optimized_ms'] > 0
            print(f"Meshing {case['name']}: {case['reference_ms']:.3f} -> "
                  f"{case['optimized_ms']:.3f} ms ({case['speedup']:.2f}x), {meshing['profile']} profile")
        streaming = json.loads((artifacts / 'voxel-streaming.json').read_text(encoding='utf-8'))
        assert streaming['schema'] == 'peach.voxel-streaming/1' and streaming['commit'] == revision
        assert streaming['window_chunks'] == 25 and streaming['rebuilt_chunks'] == 15
        assert streaming['reused_chunks'] == 10 and streaming['churn_edits_verified'] == 32
        assert streaming['interior_edit_rebuilds'] == 1 and streaming['boundary_edit_rebuilds'] == 2
        (artifacts / 'world-verification.json').write_text(
            json.dumps(report, indent=2) + '\n', encoding='utf-8',
        )
        print(f"World: {report['unique_generated_blocks']:,} actual blocks, "
              f"{report['resident_peak']} resident chunks peak, "
              f"{report['disk_pages']} saved pages; edit/revisit/reopen verified.")
    finally:
        shutil.rmtree(parent)


if __name__ == '__main__':
    main()
