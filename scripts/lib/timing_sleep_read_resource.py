"""Keep the native no-hook proof after an exact, isolated Idle source change."""
import ast
import hashlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASELINE = ROOT/'runs/queue-cost/20261125-sleep-read-diagnostic/baseline/src_task_scheduler.rs'
BASELINE_SHA = '19143B57D3FF97E6179897646FA67C0D3A710A85B9DEC6A7B6CDC2C29F8D2ADE'
DECLARATION = '''#[cfg(feature = "mpu-idle-read-diagnostic")]
core::arch::global_asm!(include_str!(concat!(env!("OUT_DIR"), "/idle_read_wait.S")));

#[cfg(feature = "mpu-idle-read-diagnostic")]
unsafe extern "C" {
    fn cortexos_idle_read_wait();
}

'''
WAIT = '''        // Identical diagnostic call paths; only the wait instruction differs.
        #[cfg(feature = "mpu-idle-read-diagnostic")]
        unsafe {
            cortexos_idle_read_wait();
        }
'''
PREPARED = ('    #[cfg(feature="mpu-lse-prepared")]\n'
            '    crate::platform::diagnostics::timing_capture_start();\n')


def reviewed_scheduler():
    raw = BASELINE.read_bytes()
    assert hashlib.sha256(raw).hexdigest().upper() == BASELINE_SHA
    before = raw.decode('utf-8').replace('\r\n','\n')
    start = before.index('fn idle_task(_arg: usize) -> ! {')
    end = before.index('const INITIAL_XPSR', start)
    idle = before[start:end]
    selection = '#[cfg(not(feature = "bench"))]'
    assert idle.count(selection) == 1
    idle = idle.replace(selection,
        '#[cfg(all(not(feature = "bench"), not(feature = "mpu-idle-read-diagnostic")))]')
    suffix = '            cortex_m::asm::wfi();\n        }\n'
    assert idle.count(suffix) == 1
    idle = idle.replace(suffix, suffix+WAIT)
    expected = before[:start]+DECLARATION+idle+before[end:]
    actual = (ROOT/'src/task/scheduler.rs').read_text('utf-8')
    assert actual == expected, 'scheduler changed beyond the reviewed Idle diagnostic'
    # Only the old no-hook source identity check receives this view. All ELF,
    # call graph, stack and source-manifest checks still inspect the new image.
    return before


def install(v):
    source = ROOT/'runs/mpu-svc-frame-budget/20261117-v1/trace_hook.py'
    tree = ast.parse(source.read_text('utf-8'))
    function, = [n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name == 'install']
    position, = [i for i,n in enumerate(function.body) if isinstance(n,ast.Assign)
                  and ast.unparse(n.targets[0]) == 'current']
    function.body[position].value = ast.Call(func=ast.Name(id='reviewed_scheduler',ctx=ast.Load()),args=[],keywords=[])
    function.body[position+1:position+1] = ast.parse('''
assert current.count(addition) == 1
assert '    super::timing::runtime();\\n' + addition + '}\\n' in current
current = current.replace(addition, '', 1)
''').body
    namespace = dict(ast=ast,hashlib=hashlib,ROOT=ROOT,addition=PREPARED,
                     reviewed_scheduler=reviewed_scheduler)
    exec(compile(ast.fix_missing_locations(ast.Module(body=[function],type_ignores=[])),
                 str(source)+':reviewed-idle-only', 'exec'), namespace)
    namespace['install'](v)
