.syntax unified
.thumb
.section .text.reset,"ax",%progbits
.global reset
.type reset,%function
.thumb_func
reset:
    cpsid i
    ldr r0, =__stack_top
    msr msp, r0
    movs r0, #0
    msr control, r0
    isb
    ldr r0, =0xe000ed08
    ldr r1, =__vectors
    str r1, [r0]
    dsb
    isb

    ldr r0, =__data_load
    ldr r1, =__data_start
    ldr r2, =__data_end
copy_data:
    cmp r1, r2
    bhs prepare_bss
    ldr r3, [r0]
    str r3, [r1]
    adds r0, #4
    adds r1, #4
    b copy_data

prepare_bss:
    ldr r1, =__bss_start
    ldr r2, =__bss_end
    movs r3, #0
clear_bss:
    cmp r1, r2
    bhs enter_rust
    str r3, [r1]
    adds r1, #4
    b clear_bss
enter_rust:
    @ The linker can place reset more than 2 KiB from the Rust entry.
    ldr r0, =startup_complete
    bx r0
.size reset, . - reset
.ltorg
