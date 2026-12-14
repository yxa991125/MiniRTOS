/* STM32F407VET6 C63A board profile.
 *
 * The STM32F407VET6 provides 512 KiB FLASH and 128 KiB SRAM on the
 * main SRAM region. CCM is intentionally not used by the first bring-up
 * linker script so task stacks and static buffers stay in normal SRAM.
 */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 512K
  RAM   : ORIGIN = 0x20000000, LENGTH = 128K
}

__cortexos_flash_start = ORIGIN(FLASH);
__cortexos_flash_size = LENGTH(FLASH);
__cortexos_ram_start = ORIGIN(RAM);
__cortexos_ram_size = LENGTH(RAM);
__cortexos_board_id = 2;

_stack_start = ORIGIN(RAM) + LENGTH(RAM);
__STACK_START = _stack_start;
