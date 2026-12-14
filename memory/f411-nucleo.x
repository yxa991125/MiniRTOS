/* STM32F411 Nucleo */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 512K
  RAM   : ORIGIN = 0x20000000, LENGTH = 128K
}

__cortexos_flash_start = ORIGIN(FLASH);
__cortexos_flash_size = LENGTH(FLASH);
__cortexos_ram_start = ORIGIN(RAM);
__cortexos_ram_size = LENGTH(RAM);
__cortexos_board_id = 1;

_stack_start = ORIGIN(RAM) + LENGTH(RAM);
__STACK_START = _stack_start;
