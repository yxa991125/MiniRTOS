/* QEMU netduinoplus2 (STM32F405). */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 1024K
  RAM   : ORIGIN = 0x20000000, LENGTH = 128K
}

__cortexos_flash_start = ORIGIN(FLASH);
__cortexos_flash_size = LENGTH(FLASH);
__cortexos_ram_start = ORIGIN(RAM);
__cortexos_ram_size = LENGTH(RAM);
