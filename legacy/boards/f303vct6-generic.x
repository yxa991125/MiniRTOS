/* STM32F303VCT6 generic board profile.
 *
 * STM32F303VC has 256 KiB FLASH and 40 KiB main SRAM. The 8 KiB CCM
 * region is intentionally not used by this first bring-up linker script.
 */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 256K
  RAM   : ORIGIN = 0x20000000, LENGTH = 40K
}

_stack_start = ORIGIN(RAM) + LENGTH(RAM);
__STACK_START = _stack_start;
