// SPDX-License-Identifier: Apache-2.0

#include <limits.h>
#include <src/draw/nema_gfx/lv_draw_nema_gfx_utils.h>
#include <stm32u5xx_hal.h>

#define NEMA_TIMEOUT_MS 100
#define NEMA_CL_ID_MASK 0x00ffffffU

#if LV_USE_NEMA_VG
// Stencil and command storage use the U5G9's extra SRAM bank.
static uint32_t pool[448 * 1024 / sizeof(uint32_t)]
    __attribute__((section(".nema_pool"), aligned(64)));
#else
static uint32_t pool[16 * 1024 / sizeof(uint32_t)] __attribute__((aligned(64)));
#endif
static GPU2D_HandleTypeDef gpu = {.Instance = GPU2D};
static nema_ringbuffer_t ring;
static volatile uint32_t completed_id;
static volatile uint32_t irq_count;
static uint32_t consumed_irq_count;
static volatile bool gpu_error;

static void stop_gpu(void)
{
    NVIC_DisableIRQ(GPU2D_IRQn);
    NVIC_DisableIRQ(GPU2D_ER_IRQn);
    __HAL_RCC_GPU2D_FORCE_RESET();
    __DSB();
}

static _Noreturn void gpu_failed(void)
{
    stop_gpu();
    LV_LOG_ERROR("NemaGFX failed or timed out");
    while (1) {
        __WFE();
    }
}

// cortex-m-rt uses the PAC interrupt names for its vector table.
void bitbox_gpu2d_irq(void) __asm__("GPU2D");
void bitbox_gpu2d_error_irq(void) __asm__("GPU2D_ER");

void bitbox_gpu2d_irq(void)
{
    HAL_GPU2D_IRQHandler(&gpu);
    __DSB();
}

void bitbox_gpu2d_error_irq(void)
{
    stop_gpu();
    gpu_error = true;
    __SEV();
    __DSB();
}

void HAL_GPU2D_CommandListCpltCallback(GPU2D_HandleTypeDef* handle, uint32_t id)
{
    LV_UNUSED(handle);
    completed_id = id;
    irq_count++;
    __SEV();
}

int32_t nema_sys_init(void)
{
#if LV_USE_NEMA_VG
    __HAL_RCC_SRAM6_CLK_ENABLE();
    __DSB();
    // The NOLOAD section needs word writes before subword accesses if ECC is enabled.
    for (size_t i = 0; i < sizeof(pool) / sizeof(pool[0]); i++) {
        ((volatile uint32_t*)pool)[i] = 0;
    }
    __DSB();
#endif
    __HAL_RCC_GPU2D_CLK_ENABLE();
    __HAL_RCC_DCACHE2_CLK_ENABLE();
    stop_gpu();
    __HAL_RCC_GPU2D_RELEASE_RESET();
    __DSB();
    gpu_error = false;
    completed_id = 0;
    irq_count = 0;
    consumed_irq_count = 0;
    if (HAL_GPU2D_Init(&gpu) != HAL_OK ||
        tsi_malloc_init_pool_aligned(0, pool, (uintptr_t)pool, sizeof(pool), 1, 8) != 0) {
        gpu_failed();
    }
    NVIC_ClearPendingIRQ(GPU2D_IRQn);
    NVIC_ClearPendingIRQ(GPU2D_ER_IRQn);
    NVIC_SetPriority(GPU2D_IRQn, 7);
    NVIC_SetPriority(GPU2D_ER_IRQn, 7);
    NVIC_EnableIRQ(GPU2D_IRQn);
    NVIC_EnableIRQ(GPU2D_ER_IRQn);
    ring.bo = nema_buffer_create(1024);
    if (nema_rb_init(&ring, 1) < 0) {
        gpu_failed();
    }
    return 0;
}

uint32_t nema_reg_read(uint32_t reg)
{
    return HAL_GPU2D_ReadRegister(&gpu, reg);
}

void nema_reg_write(uint32_t reg, uint32_t value)
{
    // Publish command buffers before the GPU can fetch them.
    __DMB();
    HAL_GPU2D_WriteRegister(&gpu, reg, value);
}

static void wait_for_gpu(uint32_t started)
{
    if (gpu_error || (uint32_t)(HAL_GetTick() - started) >= NEMA_TIMEOUT_MS) {
        gpu_failed();
    }
    __WFE();
}

int nema_wait_irq_cl(int id)
{
    uint32_t started = HAL_GetTick();
    // The library wraps command IDs at 24 bits after draining the last submission.
    while (((completed_id - (uint32_t)id) & NEMA_CL_ID_MASK) > (NEMA_CL_ID_MASK >> 1)) {
        wait_for_gpu(started);
    }
    if (gpu_error) {
        gpu_failed();
    }
    __DMB();
    return 0;
}

int nema_wait_irq(void)
{
    uint32_t started = HAL_GetTick();
    while (irq_count == consumed_irq_count) {
        wait_for_gpu(started);
    }
    consumed_irq_count = irq_count;
    if (gpu_error) {
        gpu_failed();
    }
    __DMB();
    return 0;
}

int nema_wait_irq_brk(int id)
{
    LV_UNUSED(id);
    uint32_t started = HAL_GetTick();
    while (nema_reg_read(GPU2D_BREAKPOINT) == 0) {
        wait_for_gpu(started);
    }
    if (gpu_error) {
        gpu_failed();
    }
    __DMB();
    return 0;
}

void* nema_host_malloc(size_t size)
{
    if (size > INT_MAX) {
        gpu_failed();
    }
    void* ptr = tsi_malloc((int)size);
    if (ptr == NULL) {
        gpu_failed();
    }
    return ptr;
}

void nema_host_free(void* ptr)
{
    tsi_free(ptr);
}

nema_buffer_t nema_buffer_create(int size)
{
    if (size <= 0) {
        gpu_failed();
    }
    void* ptr = nema_host_malloc((size_t)size);
    return (nema_buffer_t){.base_virt = ptr, .base_phys = (uintptr_t)ptr, .size = size};
}

nema_buffer_t nema_buffer_create_pool(int id, int size)
{
    LV_UNUSED(id);
    return nema_buffer_create(size);
}

void* nema_buffer_map(nema_buffer_t* buffer)
{
    return buffer->base_virt;
}

void nema_buffer_unmap(nema_buffer_t* buffer)
{
    LV_UNUSED(buffer);
}

void nema_buffer_destroy(nema_buffer_t* buffer)
{
    if (buffer->fd != -1) {
        tsi_free(buffer->base_virt);
        *buffer = (nema_buffer_t){.fd = -1};
    }
}

uintptr_t nema_buffer_phys(nema_buffer_t* buffer)
{
    return buffer->base_phys;
}

void nema_buffer_flush(nema_buffer_t* buffer)
{
    LV_UNUSED(buffer);
    __DMB();
}

// LVGL and the allocator run only on the main thread; IRQs only report completion.
int nema_mutex_lock(int id)
{
    LV_UNUSED(id);
    return 0;
}

int nema_mutex_unlock(int id)
{
    LV_UNUSED(id);
    return 0;
}

static int checked_nema_init(void)
{
    int status = nema_init();
    if (status != 0) {
        gpu_failed();
    }
    return status;
}

#if LV_USE_NEMA_VG
static void checked_nema_vg_init(int width, int height)
{
    nema_vg_init(width, height);
    if (nema_vg_get_error() != NEMA_VG_ERR_NO_ERROR) {
        gpu_failed();
    }
}
#endif

// Stop on initialization failures before LVGL submits drawing commands.
#define nema_init checked_nema_init
#if LV_USE_NEMA_VG
    #define nema_vg_init checked_nema_vg_init
#endif
#include <src/draw/nema_gfx/lv_draw_nema_gfx.c>
#undef nema_init
#if LV_USE_NEMA_VG
    #undef nema_vg_init
#endif
