"""Bind the retained Idle stack proof to the diagnostic's stackless wait leaf."""
import ast
from pathlib import Path


def install_idle(selected):
    source = Path(selected.__file__)
    tree = ast.parse(source.read_text('utf-8'))
    fn, = [n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name == 'close_idle']
    address, = [n for n in ast.walk(fn) if isinstance(n,ast.Assign)
                 and ast.unparse(n) == 'base, offset = (hint & ~15, hint & 15)']
    replacement = ast.parse('''
base = code[2].operands[1].imm | (code[3].operands[1].imm << 16)
offset = code[4].operands[1].mem.disp
assert 0x20000000 <= base < 0x20010000 and 0 <= offset < 4096 and base + offset == hint
''').body
    class Address(ast.NodeTransformer):
        def visit_Assign(self, node):
            return replacement if node is address else self.generic_visit(node)
    fn = Address().visit(fn)
    target, = [n for n in ast.walk(fn) if isinstance(n,ast.Constant) and n.value == '__wfi']
    target.value = 'cortexos_idle_read_wait'
    # Keep the exact four-byte WFI/BX LR and complete Idle instruction checks.
    exec(compile(ast.fix_missing_locations(ast.Module(body=[fn],type_ignores=[])),
                 str(source)+':diagnostic-stackless-wait', 'exec'),selected.__dict__)
