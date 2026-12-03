SECTIONS
{
  .cortexos.identity : ALIGN(4)
  {
    KEEP(*(.cortexos.identity));
  } > FLASH
}
INSERT AFTER .rodata;
