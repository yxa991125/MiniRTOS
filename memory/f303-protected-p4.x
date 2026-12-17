/* Main SRAM is split between kernel and tasks. MSP uses separate CCM SRAM. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 256K
  RAM   : ORIGIN = 0x20000000, LENGTH = 20K
  USER  : ORIGIN = 0x20005000, LENGTH = 20K
  MSP   : ORIGIN = 0x10000000, LENGTH = 8K
}
_stack_start = ORIGIN(MSP) + LENGTH(MSP);
_stack_end = ORIGIN(MSP);
__cortexos_flash_start = ORIGIN(FLASH);
__cortexos_flash_size = LENGTH(FLASH);
__cortexos_ram_start = ORIGIN(RAM);
__cortexos_ram_size = LENGTH(RAM);
__cortexos_user_start = ORIGIN(USER);
__cortexos_user_size = LENGTH(USER);
__cortexos_msp_size = LENGTH(MSP);
__cortexos_board_id = 3;
ASSERT(ORIGIN(FLASH) == 0x08000000 && LENGTH(FLASH) == 256K, "invalid F303 Flash");
ASSERT(ORIGIN(RAM) == 0x20000000 && LENGTH(RAM) == 20K, "invalid kernel RAM budget");
ASSERT(ORIGIN(RAM) + LENGTH(RAM) == ORIGIN(USER), "invalid kernel/task boundary");
ASSERT(ORIGIN(USER) + LENGTH(USER) == 0x2000A000, "invalid task RAM budget");
ASSERT(_stack_end == 0x10000000 && _stack_start == 0x10002000, "MSP must occupy CCM");
