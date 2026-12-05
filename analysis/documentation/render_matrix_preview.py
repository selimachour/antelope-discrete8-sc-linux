#!/usr/bin/env python3
"""Render the README Matrix illustration using an isolated synthetic app copy.

Linux developer helper: needs cached Cargo dependencies, Xvfb, ImageMagick's
import command and X11/XTest libraries. Never opens audio hardware. Production
sources and the normal d8control executable are left unchanged.
"""
import ctypes, hashlib, json, os, select, shutil, subprocess, tempfile, time
from pathlib import Path

root=Path(__file__).resolve().parents[2]
asset=root/'docs/images/matrix-preview.png'
asset.parent.mkdir(parents=True,exist_ok=True)
with tempfile.TemporaryDirectory(prefix='d8-readme-',dir='/tmp') as td:
    work=Path(td)
    for name in ['Cargo.toml','Cargo.lock','Todo.md','changelog.md','routing-captured.d8routes']:
        shutil.copy2(root/name,work/name)
    shutil.copytree(root/'crates',work/'crates')
    manifest=work/'crates/d8-gui/Cargo.toml'
    assert manifest.read_text().count('name = "d8control"') == 1
    manifest.write_text(manifest.read_text().replace('name = "d8control"','name = "d8control-readme-preview"'))
    src=work/'crates/d8-gui/src/main.rs'
    source_hash=hashlib.sha256(src.read_bytes()).hexdigest()
    s=src.read_text().replace('let options = Options::parse();','let mut options = Options::parse(); options.dry_run=true; options.observe=false; options.device=None;')
    s=s.replace('.with_inner_size([1000.0, 760.0])','.with_inner_size([1440.0, 780.0])')
    needle='        self.poll_events();\n        self.meter_feed.install(context);'
    assert s.count(needle)==1
    s=s.replace(needle,'''        self.poll_events();
        if self.preview && self.connected && !self.syncing {
            let demo=documentation_snapshot(context.input(|i|i.time));
            self.apply_snapshot(demo);
            self.tab=Tab::Matrix;
            self.appearance.selected=theme::Theme::Midnight;
            self.meter_feed.publish(demo.meters,Instant::now());
            context.request_repaint_after(Duration::from_millis(33));
        }
        self.meter_feed.install(context);''')
    s+='''
fn documentation_snapshot(t:f64)->DeviceSnapshot {
    use d8_engine::{SimulatedTransport,MixerState,MeterLevel,Output,OutputState,AuraSend,AuraReturn};
    let mut s=SimulatedTransport::default().snapshot();
    for (i,gain) in [24,18,12,6,21,9,15,27].into_iter().enumerate() {
        s.preamps[i].gain=Some(Gain::new(gain).unwrap());s.preamps[i].raw_gain=gain as i8;
    }
    s.preamps[1].input=Some(InputType::Instrument);s.preamps[1].raw_input=2;
    s.preamps[4].input=Some(InputType::Line);s.preamps[4].raw_input=1;
    for mix in 0..4 {
        for ch in 0..8 {
            let db=match mix {
                0=>[-6,-9,-18,-24,-12,-30,-21,-15][ch],
                1=>[-90,-90,-12,-18,-90,-24,-15,-90][ch],
                2=>[-12,-6,-21,-18,-9,-24,-30,-12][ch],
                _=>[-90,-90,-24,-15,-90,-18,-21,-90][ch],
            };
            let pan=[-8,8,0,-15,15,0,-6,6][ch];
            s.mixes[mix][ch]=MixerState::new(db,pan).unwrap().with_mute(mix==0 && ch==5);
        }
    }
    s.outputs=Output::ALL.map(|o|OutputState::from_raw(o,[24,30,26,32][o.index()],0));
    s.aura_sends[0]=AuraSend::new(-20,32).unwrap();s.aura_sends[4]=AuraSend::new(-26,32).unwrap();
    s.aura_returns=[AuraReturn::from_raw(18).unwrap(),AuraReturn::from_raw(224).unwrap(),AuraReturn::from_raw(24).unwrap(),AuraReturn::from_raw(224).unwrap()];
    for (i,base,phase) in [(0,15.0,0.0),(1,24.0,1.0),(4,30.0,2.0),(7,36.0,3.0)] {
        let level=MeterLevel::from_raw((base+4.0*(t*1.6+phase).sin()).round() as u8);
        s.meters.inputs[i]=level;s.meters.preamps[i]=level;
    }
    s.meters.monitor1=[MeterLevel::from_raw(17),MeterLevel::from_raw(19)];
    s.meters.headphones1=[MeterLevel::from_raw(24),MeterLevel::from_raw(26)];
    s.meters.aura_input=MeterLevel::from_raw(30);s.meters.aura_output=[MeterLevel::from_raw(34),MeterLevel::from_raw(36)];
    s
}
'''
    src.write_text(s)
    env=dict(os.environ,CARGO_TARGET_DIR=str(root/'target'))
    with open('/tmp/d8-readme-build.log','w') as log:
        subprocess.run(['cargo','build','-p','d8-gui','--offline'],cwd=work,env=env,stdout=log,stderr=log,check=True)
    r,w=os.pipe()
    x=subprocess.Popen(['Xvfb','-displayfd',str(w),'-screen','0','1440x780x24','-nolisten','tcp'],pass_fds=(w,),stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    os.close(w);app=None
    try:
        assert select.select([r],[],[],10)[0]
        display=':'+os.read(r,80).decode().strip()
        env.update(DISPLAY=display,WINIT_UNIX_BACKEND='x11',WGPU_BACKEND='gl',LIBGL_ALWAYS_SOFTWARE='1',XDG_STATE_HOME=str(work/'state'))
        env.pop('WAYLAND_DISPLAY',None)
        prefs=work/'state/d8control/preferences.json';prefs.parent.mkdir(parents=True);prefs.write_text('{"mixer_layout":"regular","show_auraverb_send":false}')
        with open('/tmp/d8-readme-preview.log','w') as log:
            app=subprocess.Popen([str(root/'target/debug/d8control-readme-preview'),'--dry-run','--routing',str(work/'routing-captured.d8routes')],cwd=work,env=env,stdout=log,stderr=log)
        time.sleep(4)
        assert app.poll() is None,Path('/tmp/d8-readme-preview.log').read_text()
        lib=ctypes.CDLL('libX11.so.6');xt=ctypes.CDLL('libXtst.so.6')
        lib.XOpenDisplay.argtypes=[ctypes.c_char_p];lib.XOpenDisplay.restype=ctypes.c_void_p;lib.XFlush.argtypes=[ctypes.c_void_p]
        xd=lib.XOpenDisplay(display.encode());xt.XTestFakeMotionEvent.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_ulong]
        xt.XTestFakeMotionEvent(xd,-1,1439,779,0);lib.XFlush(xd);time.sleep(.2)
        subprocess.run(['import','-display',display,'-window','root',str(asset)],check=True)
        # Read the producer's cost; this active synthetic scene is a separate workload.
        def stats():
            fields=Path(f'/proc/{app.pid}/stat').read_text().rsplit(')',1)[1].split()
            return (int(fields[11])+int(fields[12]))/os.sysconf('SC_CLK_TCK'),int(fields[21])*os.sysconf('SC_PAGE_SIZE')/1048576
        start=time.monotonic();c0,r0=stats();time.sleep(5);c1,r1=stats();elapsed=time.monotonic()-start
        info=dict(image=str(asset.relative_to(root)),dimensions=[1440,780],kind='actual egui Matrix rendering with simulated readings',hardware_access=False,production_sources_changed=False,temporary_workspace=True,source_main_sha256=source_hash,active_input_channels=[1,2,5,8],build='debug, temporary documentation scene',environment='private Xvfb/Mesa software OpenGL',warmup_seconds=4,observation_seconds=elapsed,cpu_percent_one_core=(c1-c0)/elapsed*100,rss_initial_mib=r0,rss_final_mib=r1,image_sha256=hashlib.sha256(asset.read_bytes()).hexdigest())
        out=root/'analysis/documentation/readme_preview.json';out.parent.mkdir(parents=True,exist_ok=True);out.write_text(json.dumps(info,indent=2)+'\n');print(json.dumps(info),flush=True)
    finally:
        for child in [app,x]:
            if child and child.poll() is None:
                child.terminate()
                try:child.wait(timeout=5)
                except subprocess.TimeoutExpired:child.kill();child.wait()
        os.close(r)
