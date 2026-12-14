/* STM32F407VET6 C63A: reserve main SRAM for the protected runtime; CCM unused. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 512K
  RAM   : ORIGIN = 0x20000000, LENGTH = 64K
  USER  : ORIGIN = 0x20010000, LENGTH = 56K
  MSP   : ORIGIN = 0x2001E000, LENGTH = 8K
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
__cortexos_board_id = 2;
ASSERT(ORIGIN(RAM) + LENGTH(RAM) <= ORIGIN(USER), "kernel and task memory overlap");
ASSERT(ORIGIN(USER) + LENGTH(USER) == ORIGIN(MSP), "invalid protected memory budget");
