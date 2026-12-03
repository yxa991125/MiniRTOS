/* Explicit protected-runtime acceptance layout, not a default-APP claim. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 512K
  RAM   : ORIGIN = 0x20000000, LENGTH = 64K
  USER  : ORIGIN = 0x20010000, LENGTH = 56K
  MSP   : ORIGIN = 0x2001E000, LENGTH = 8K
}
_stack_start = ORIGIN(MSP) + LENGTH(MSP);
_stack_end = ORIGIN(MSP);
ASSERT(ORIGIN(RAM) + LENGTH(RAM) <= ORIGIN(USER), "kernel and task memory overlap");
ASSERT(ORIGIN(USER) + LENGTH(USER) == ORIGIN(MSP), "invalid protected memory budget");
