.syntax unified
.cpu cortex-m4
.fpu fpv4-sp-d16
.thumb
.section .text,"ax",%progbits
.macro function name
.global \name
.type \name,%function
.thumb_func
\name:
.endm
.macro end name
.size \name,.-\name
.endm

function leaf32
push {r4,lr}
sub sp,#24
add sp,#24
pop {r4,pc}
end leaf32
.global leaf_alias
.thumb_set leaf_alias,leaf32

function parent48
push {r4,lr}
sub sp,#8
bl leaf32
add sp,#8
pop {r4,pc}
end parent48

function tail32
push {r4,lr}
pop {r4,lr}
b.w leaf32
end tail32

function literal40
push {r4,lr}
ldr r3,=leaf32
blx r3
pop {r4,pc}
end literal40
.ltorg

function unknown_target
push {r4,lr}
blx r3
pop {r4,pc}
end unknown_target

function prefix56
push {r4,lr}
sub sp,#16
bl leaf32
.global prefix56_callback
prefix56_callback:
blx r3
add sp,#16
pop {r4,pc}
end prefix56

function prefix_unknown_prelude
push {r4,lr}
blx r2
.global prefix_unknown_callback
prefix_unknown_callback:
blx r3
pop {r4,pc}
end prefix_unknown_prelude

function prefix_it
push {r4,lr}
cmp r0,#0
it eq
.global prefix_it_callback
prefix_it_callback:
blxeq r3
pop {r4,pc}
end prefix_it

function prefix_exception
push {r4,lr}
svc #1
.global prefix_exception_callback
prefix_exception_callback:
blx r3
pop {r4,pc}
end prefix_exception

function prefix_bad_stack
mov sp,r0
.global prefix_bad_stack_callback
prefix_bad_stack_callback:
blx r3
end prefix_bad_stack

function dynamic_stack
mov sp,r0
bx lr
end dynamic_stack

function bad_return
sub sp,#8
bx lr
end bad_return

function growth_cycle
sub sp,#8
b growth_cycle
end growth_cycle

function balanced_loop
nop
b balanced_loop
end balanced_loop

function fp80
vpush {d8-d15}
sub sp,#16
add sp,#16
vpop {d8-d15}
bx lr
end fp80

function frame_pointer32
push {r7,lr}
mov r7,sp
sub sp,#24
mov sp,r7
pop {r7,pc}
end frame_pointer32

function conditional48
push {r4,lr}
cbz r0,1f
sub sp,#8
bl leaf32
add sp,#8
1: pop {r4,pc}
end conditional48

function predicated_stack
cmp r0,#0
itt eq
subeq sp,#16
addeq sp,#16
bx lr
end predicated_stack

function recursive_call
push {r4,lr}
bl recursive_call
pop {r4,pc}
end recursive_call

function svc_leaf
svc #1
bx lr
end svc_leaf

function stack_bank
msr psp,r0
bx lr
end stack_bank

function malformed
.hword 0xF000
end malformed

function table_branch
tbb [pc,r0]
end table_branch

function interior_call
push {r4,lr}
bl leaf32+2
pop {r4,pc}
end interior_call

function writeback_stack
str r0,[sp,#-4]!
ldr r0,[sp],#4
bx lr
end writeback_stack

function writable_pointer
push {r4,lr}
movw r0,#0
movt r0,#0x2000
ldr r3,[r0]
blx r3
pop {r4,pc}
end writable_pointer

.global unsized_entry
.type unsized_entry,%function
.thumb_func
unsized_entry:
bx lr

function wide_immediate260
subw sp,sp,#260
addw sp,sp,#260
bx lr
end wide_immediate260

function llvm_single_save40
push {r4,r5,r6,r7,lr}
add r7,sp,#12
str r8,[sp,#-4]!
sub sp,#16
add sp,#16
ldr r8,[sp],#4
pop {r4,r5,r6,r7,pc}
end llvm_single_save40

function negative_postindex4
str r0,[sp],#-4
ldr r1,[sp,#4]!
bx lr
end negative_postindex4

function indexed_stack_unknown
str r0,[sp,r1]
mov sp,r2
bx lr
end indexed_stack_unknown

.balign 4
function guarded_tbb40
push {r4,lr}
cmp r0,#1
bhi .Lbyte_default
tbb [pc,r0]
.Lbyte_table:
.byte (.Lbyte_a-.Lbyte_table)/2, (.Lbyte_b-.Lbyte_table)/2
.Lbyte_a:
bl leaf32
b .Lbyte_default
.Lbyte_b:
sub sp,#24
add sp,#24
.Lbyte_default:
pop {r4,pc}
end guarded_tbb40

function guarded_tbh40
push {r4,lr}
cmp r0,#2
bhs .Lhalf_default
tbh [pc,r0,lsl #1]
.Lhalf_table:
.hword (.Lhalf_a-.Lhalf_table)/2, (.Lhalf_b-.Lhalf_table)/2
.space 520,0
.Lhalf_a:
bl leaf32
b .Lhalf_default
.Lhalf_b:
sub sp,#24
add sp,#24
.Lhalf_default:
pop {r4,pc}
end guarded_tbh40

function stale_flags_table
cmp r0,#1
adds r1,#1
bhi .Lstale_exit
tbb [pc,r0]
.Lstale_table:
.byte (.Lstale_exit-.Lstale_table)/2, (.Lstale_exit-.Lstale_table)/2
.Lstale_exit:
bx lr
end stale_flags_table

function changed_index_table
cmp r0,#1
mov r0,r1
bhi .Lchanged_exit
tbb [pc,r0]
.Lchanged_table:
.byte (.Lchanged_exit-.Lchanged_table)/2, (.Lchanged_exit-.Lchanged_table)/2
.Lchanged_exit:
bx lr
end changed_index_table

function call_flags_table
push {r4,lr}
cmp r4,#1
bl leaf32
bhi .Lcallflags_exit
tbb [pc,r4]
.Lcallflags_table:
.byte (.Lcallflags_exit-.Lcallflags_table)/2, (.Lcallflags_exit-.Lcallflags_table)/2
.Lcallflags_exit:
pop {r4,pc}
end call_flags_table

function bypass_guard_table
cbz r1,.Lbypass_jump
cmp r0,#1
bhi .Lbypass_exit
.Lbypass_jump:
tbb [pc,r0]
.Lbypass_table:
.byte (.Lbypass_exit-.Lbypass_table)/2, (.Lbypass_exit-.Lbypass_table)/2
.Lbypass_exit:
bx lr
end bypass_guard_table

function wrap_index_table
cmp r0,#1
bhi .Lwrap_exit
sub r0,#1
tbb [pc,r0]
.Lwrap_table:
.byte (.Lwrap_exit-.Lwrap_table)/2, (.Lwrap_exit-.Lwrap_table)/2
.Lwrap_exit:
bx lr
end wrap_index_table

function data_target_table
movs r0,#0
tbb [pc,r0]
.byte 0,0
bx lr
end data_target_table

function outside_target_table
movs r0,#0
tbb [pc,r0]
.byte 255,0
bx lr
end outside_target_table

function too_short_table
cmp r0,#2
bhi .Lshort_exit
tbb [pc,r0]
.Lshort_table:
.byte (.Lshort_exit-.Lshort_table)/2, (.Lshort_exit-.Lshort_table)/2
.Lshort_exit:
bx lr
end too_short_table

function joined_indices40
push {r4,lr}
cbz r1,.Ljoined_one
movs r0,#0
b .Ljoined_jump
.Ljoined_one:
movs r0,#1
.Ljoined_jump:
tbb [pc,r0]
.Ljoined_table:
.byte (.Ljoined_a-.Ljoined_table)/2, (.Ljoined_b-.Ljoined_table)/2
.Ljoined_a:
bl leaf32
b .Ljoined_exit
.Ljoined_b:
sub sp,#16
add sp,#16
.Ljoined_exit:
pop {r4,pc}
end joined_indices40

function taken_guard40
push {r4,lr}
cmp r0,#1
bls .Ltaken_jump
b .Ltaken_exit
.Ltaken_jump:
tbb [pc,r0]
.Ltaken_table:
.byte (.Ltaken_a-.Ltaken_table)/2, (.Ltaken_exit-.Ltaken_table)/2
.Ltaken_a:
bl leaf32
.Ltaken_exit:
pop {r4,pc}
end taken_guard40

function signed_guard_table
cmp r0,#1
bgt .Lsigned_exit
tbb [pc,r0]
.Lsigned_table:
.byte (.Lsigned_exit-.Lsigned_table)/2, (.Lsigned_exit-.Lsigned_table)/2
.Lsigned_exit:
bx lr
end signed_guard_table

function integer_counter_loop
movs r0,#0
.Lcounter_loop:
adds r0,#1
cmp r0,#255
bne .Lcounter_loop
bx lr
end integer_counter_loop

function it_guard40
push {r4,lr}
cmp r0,#3
itt ls
subls r0,#2
cmpls r0,#1
bhi .Litguard_exit
tbb [pc,r0]
.Litguard_table:
.byte (.Litguard_a-.Litguard_table)/2, (.Litguard_exit-.Litguard_table)/2
.Litguard_a:
bl leaf32
.Litguard_exit:
pop {r4,pc}
end it_guard40

function ite_cases40
push {r4,lr}
cmp r0,#0
ite eq
moveq r1,#0
movne r1,#1
tbb [pc,r1]
.Lite_table:
.byte (.Lite_a-.Lite_table)/2, (.Lite_b-.Lite_table)/2
.Lite_a:
bl leaf32
b .Lite_exit
.Lite_b:
sub sp,#16
add sp,#16
.Lite_exit:
pop {r4,pc}
end ite_cases40

function it_changed_flags40
push {r4,lr}
cmp r0,#0
itte eq
cmpeq r1,#0
moveq r2,#0
movne r2,#1
tbb [pc,r2]
.Litflags_table:
.byte (.Litflags_a-.Litflags_table)/2, (.Litflags_exit-.Litflags_table)/2
.Litflags_a:
bl leaf32
.Litflags_exit:
pop {r4,pc}
end it_changed_flags40

function it_unknown_after_flag_write
cmp r0,#3
itt eq
subseq.w r0,r1,#2
cmpeq r0,#2
bhi .Litunknown_exit
tbb [pc,r0]
.Litunknown_table:
.byte (.Litunknown_exit-.Litunknown_table)/2, (.Litunknown_exit-.Litunknown_table)/2, (.Litunknown_exit-.Litunknown_table)/2, 0
.Litunknown_exit:
bx lr
end it_unknown_after_flag_write

function it_changed_compare_register
cmp r0,#0
it eq
moveq r0,r1
bne .Litreg_exit
tbb [pc,r0]
.Litreg_table:
.byte (.Litreg_exit-.Litreg_table)/2, (.Litreg_exit-.Litreg_table)/2
.Litreg_exit:
bx lr
end it_changed_compare_register

function it_conditional_call40
push {r4,lr}
cmp r0,#0
it eq
bleq leaf32
pop {r4,pc}
end it_conditional_call40

function it_call_live_stack
push {r7,lr}
mov r7,sp
cmp r0,#0
it eq
subeq sp,#16
bl leaf32
mov sp,r7
pop {r7,pc}
end it_call_live_stack

function it_bad_early_branch
.inst.n 0xbf04
.inst.n 0xe000
nop
bx lr
end it_bad_early_branch

function it_truncated
.inst.n 0xbf04
nop
end it_truncated

function it_nested
.inst.n 0xbf04
.inst.n 0xbf08
nop
bx lr
end it_nested

function it_enter_body
cbz r0,.Litbody
cmp r0,#0
it eq
.Litbody:
moveq r1,#0
bx lr
end it_enter_body

function it_breakpoint
cmp r0,#0
it eq
bkpt #0
bx lr
end it_breakpoint

.macro spill_begin name
function \name
push {r4,lr}
sub sp,#16
mov r1,r0
str r1,[sp]
cmp r0,#1
bhi .Lspill_exit_\name
.endm
.macro spill_end name
ldr r1,[sp]
tbb [pc,r1]
.Lspill_table_\name:
.byte (.Lspill_a_\name-.Lspill_table_\name)/2, (.Lspill_exit_\name-.Lspill_table_\name)/2
.Lspill_a_\name:
bl leaf32
.Lspill_exit_\name:
add sp,#16
pop {r4,pc}
end \name
.endm

spill_begin spill_copy56
spill_end spill_copy56

spill_begin spill_disjoint56
str r2,[sp,#4]
spill_end spill_disjoint56

spill_begin spill_disjoint_double56
strd r2,r3,[sp,#8]
spill_end spill_disjoint_double56

spill_begin spill_register_reassigned56
mov r1,r3
spill_end spill_register_reassigned56

spill_begin spill_byte_overwrite
strb r2,[sp,#1]
spill_end spill_byte_overwrite

spill_begin spill_halfword_overwrite
strh r2,[sp,#2]
spill_end spill_halfword_overwrite

spill_begin spill_double_overwrite
strd r2,r3,[sp]
spill_end spill_double_overwrite

spill_begin spill_unknown_pointer
str r2,[r3]
spill_end spill_unknown_pointer

spill_begin spill_unknown_index
str r2,[sp,r3]
spill_end spill_unknown_index

spill_begin spill_implicit_store
stmia r3!,{r2}
spill_end spill_implicit_store

spill_begin spill_unaligned_store
str r2,[sp,#1]
spill_end spill_unaligned_store

spill_begin spill_wrapped_overlap
add r3,sp,#4
movw r4,#0xfffc
movt r4,#0xffff
add r3,r3,r4
str r2,[r3]
spill_end spill_wrapped_overlap

spill_begin spill_wrapped_disjoint56
add r3,sp,#8
movw r4,#0xfffc
movt r4,#0xffff
add r3,r3,r4
str r2,[r3]
spill_end spill_wrapped_disjoint56

spill_begin spill_conditional_overwrite
cmp r0,#0
it eq
streq r2,[sp]
spill_end spill_conditional_overwrite

spill_begin spill_reallocated
add sp,#16
sub sp,#16
spill_end spill_reallocated

spill_begin spill_known_replacement24
movs r2,#1
str r2,[sp]
spill_end spill_known_replacement24

.macro call_spill_begin name
function \name
push {r4,lr}
sub sp,#16
mov r4,r0
str r4,[sp]
cmp r4,#1
bhi .Lspill_exit_\name
.endm
call_spill_begin spill_call_invalidates
bl leaf32
spill_end spill_call_invalidates

call_spill_begin spill_svc_invalidates
svc #1
spill_end spill_svc_invalidates

call_spill_begin spill_bkpt_invalidates
bkpt #0
spill_end spill_bkpt_invalidates

function spill_debug56
push {r4,lr}
sub sp,#16
subs r0,#1
mov r1,r0
str r1,[sp]
cmp r0,#1
bhi .Lspill_exit_spill_debug56
spill_end spill_debug56

function spill_frame_pointer64
push {r4,r5,r7,lr}
mov r7,sp
sub sp,#16
mov r1,r0
str r1,[r7,#-16]
cmp r0,#1
bhi .Lframe_exit
ldr r1,[r7,#-16]
tbb [pc,r1]
.Lframe_table:
.byte (.Lframe_a-.Lframe_table)/2, (.Lframe_exit-.Lframe_table)/2
.Lframe_a:
bl leaf32
.Lframe_exit:
add sp,#16
pop {r4,r5,r7,pc}
end spill_frame_pointer64

function spill_missing_predecessor
push {r4,lr}
sub sp,#16
cbz r2,.Lmissing_cmp
mov r1,r0
str r1,[sp]
.Lmissing_cmp:
cmp r0,#1
bhi .Lspill_exit_spill_missing_predecessor
spill_end spill_missing_predecessor

function spill_both_predecessors56
push {r4,lr}
sub sp,#16
cbz r2,.Lboth_store
movs r0,#0
str r0,[sp]
b .Lboth_cmp
.Lboth_store:
str r0,[sp]
.Lboth_cmp:
cmp r0,#1
bhi .Lspill_exit_spill_both_predecessors56
spill_end spill_both_predecessors56

function spill_join_then_unknown_store
push {r4,lr}
sub sp,#16
cbz r2,.Ljoin_store
movs r0,#0
str r0,[sp]
b .Ljoin_common
.Ljoin_store:
str r0,[sp]
.Ljoin_common:
str r2,[r3]
cmp r0,#1
bhi .Lspill_exit_spill_join_then_unknown_store
spill_end spill_join_then_unknown_store

function spill_old_register_value
push {r4,lr}
sub sp,#16
str r0,[sp]
adds r0,#1
cmp r0,#1
bhi .Lspill_exit_spill_old_register_value
spill_end spill_old_register_value

function spill_unrelated_register
push {r4,lr}
sub sp,#16
str r1,[sp]
cmp r0,#1
bhi .Lspill_exit_spill_unrelated_register
spill_end spill_unrelated_register
