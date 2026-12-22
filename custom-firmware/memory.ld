/* Virtual Cortex-M board. The only startup state is the stack and reset PC. */
ENTRY(reset)
MEMORY {
    FLASH (rx) : ORIGIN = 0x08007800, LENGTH = 128K
    RAM (rw) : ORIGIN = 0x20000000, LENGTH = 144K
}
SECTIONS {
    .vectors : {
        LONG(ORIGIN(RAM) + LENGTH(RAM))
        LONG(reset)
    } > FLASH
    .text : { *(.text .text.*) *(.rodata .rodata.*) } > FLASH
    .data : { *(.data .data.*) } > RAM
    .bss (NOLOAD) : { *(.bss .bss.*) } > RAM
    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
}
ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "Guest state must live on the stack")
