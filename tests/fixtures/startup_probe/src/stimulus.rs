use crate::{app_state::*,contract::{Case,WORDS},kernel,log,monitor,reference_app,reference_app_config::DOMAINS,
    task::{self,context::startup,scheduler},timer,VARIANT};
use core::{cell::UnsafeCell,fmt,ptr,sync::atomic::{AtomicU32,Ordering}};
const PENDING:u32=(1<<28)|(1<<26);
struct Shared<T>(UnsafeCell<T>);
// Boot Thread hands immutable snapshots to its terminal panic/SysTick observer.
unsafe impl<T> Sync for Shared<T> {}
static STAGE:AtomicU32=AtomicU32::new(0);
static WATCHDOG_REQUEST:AtomicU32=AtomicU32::new(0);
static SNAPSHOTS:Shared<[[u32;32];2]>=Shared(UnsafeCell::new([[0;32];2]));
static HEADERS:Shared<[u32;8]>=Shared(UnsafeCell::new([0;8]));
static FRAMES:Shared<[u32;72]>=Shared(UnsafeCell::new([0;72]));
#[repr(C)]
pub struct Store {status:AtomicU32,words:[AtomicU32;WORDS]}
#[unsafe(no_mangle)]
pub static STARTUP_RESULT:Store=Store {status:AtomicU32::new(0),words:[const {AtomicU32::new(0)};WORDS]};
#[repr(C)]
pub struct Descriptor {
    header:[u32;8],rows:[[u32;6];4],command:fn(&'static mut CommandPrivate)->!,rx:fn(&'static mut RxPrivate)->!,
    tx:fn(&'static mut TxPrivate)->!,health:fn(&'static mut HealthPrivate)->!,proof:&'static Store,
    fault:&'static task::fault::Store,commit:fn(kernel::PreparedStart)->!,real:fn(kernel::PreparedStart)->!,
}
const fn row<T:'static>(index:usize)->[u32;6] {
    let d=DOMAINS[index];let layout=match task::image::ImageLayout::for_state::<T>(d) {Ok(v)=>v,Err(_)=>panic!("image layout")};
    [d.arena.start as u32,d.arena.size as u32,d.stack.start as u32,d.stack.size as u32,layout.state.start as u32,layout.state.size as u32]
}
#[used]
#[unsafe(no_mangle)]
pub static STARTUP_SPEC:Descriptor=Descriptor {
    header:[0x43585350,1,VARIANT,4,WORDS as u32,32,0,10],
    rows:[row::<CommandPrivate>(0),row::<RxPrivate>(1),row::<TxPrivate>(2),row::<HealthPrivate>(3)],
    command:reference_app::command,rx:reference_app::rx,tx:reference_app::tx,health:reference_app::health,
    proof:&STARTUP_RESULT,fault:&task::fault::RECORD,commit:kernel::start_prepared,real:crate::kernel_impl::start_prepared,
};
const _:()=assert!(core::mem::size_of::<Descriptor>()==160);
fn case()->Case {Case::decode(VARIANT).unwrap()}
fn read(at:usize)->u32 {unsafe {(at as *const u32).read_volatile()}}
fn write(at:usize,value:u32) {unsafe {(at as *mut u32).write_volatile(value)};cortex_m::asm::dsb();cortex_m::asm::isb();}
fn registers()->(u32,u32,u32,u32,u32) {
    let (ipsr,control,primask,faultmask,basepri):(u32,u32,u32,u32,u32);
    unsafe {core::arch::asm!("mrs {0}, ipsr","mrs {1}, control","mrs {2}, primask","mrs {3}, faultmask","mrs {4}, basepri",
        out(reg)ipsr,out(reg)control,out(reg)primask,out(reg)faultmask,out(reg)basepri,options(nostack));}
    (ipsr,control,primask,faultmask,basepri)
}
fn snapshot()->[u32;32] {
    let (ipsr,control,primask,faultmask,basepri)=registers();let trace=scheduler::trace_counters();
    [primask,faultmask,basepri,read(0xE000E010)&7,read(0xE000E014),read(0xE000ED0C)&0x700,
        read(0xE000ED18),read(0xE000ED1C),read(0xE000ED20),read(0xE000ED24)&0x70000,read(0xE000ED14)&0x203,
        read(0xE000EDFC)&0xF0000,read(0xE000E100),read(0xE000E104),read(0xE000E108),
        read(0xE000E300),read(0xE000E304),read(0xE000E308),read(0xE000E200),read(0xE000E204),read(0xE000E208),
        read(0xE000ED04)&PENDING,(read(0xE000E404)>>16)&255,(read(0xE000E424)>>16)&255,
        control,ipsr,timer::systick::now(),trace.context_switches,trace.task_creates,
        u32::from(monitor::watchdog_enabled()),read(0xE000ED88)&0xF00000,cortex_m::register::psp::read()]
}
fn headers()->[u32;8] {core::array::from_fn(|i|read(DOMAINS[i/2].arena.start+(i%2)*4))}
fn frames()->[u32;72] {core::array::from_fn(|i|read(DOMAINS[i/18].stack.end().unwrap()-72+(i%18)*4))}
pub fn watchdog_override(request:Option<u32>) {
    assert_eq!(request,Some(1500));assert_eq!(WATCHDOG_REQUEST.swap(1500,Ordering::AcqRel),0);
}
fn error(value:Result<(),kernel::StartError>)->u32 {use kernel::StartError as E;
    match value {Ok(())=>0,Err(E::InterruptsMasked)=>1,Err(E::InvalidPriorities)=>2,
        Err(E::ClockAlreadyRunning)=>3,Err(E::ClockChanged)=>4,Err(E::InvalidInterruptState)=>5,_=>u32::MAX}}
pub fn before(prepared:&kernel::PreparedStart) {
    assert_eq!(WATCHDOG_REQUEST.load(Ordering::Acquire),1500);assert!(!monitor::watchdog_enabled());
    let mut ids=[usize::MAX;8];assert_eq!(scheduler::list_tasks(&mut ids),5);
    assert_eq!(timer::systick::now(),0);assert_eq!(scheduler::trace_counters().context_switches,0);
    assert_eq!(prepared.check_commit(),Ok(()));
    write(0xE000ED04,PENDING);
    unsafe {*HEADERS.0.get()=headers();*FRAMES.0.get()=frames();(*SNAPSHOTS.0.get())[0]=snapshot();}
    unsafe {match VARIANT {
        2=>cortex_m::interrupt::disable(),3=>core::arch::asm!("cpsid f",options(nostack)),
        4=>core::arch::asm!("msr basepri, {0}",in(reg)0x80u32,options(nostack)),
        5=>(0xE000ED1F as *mut u8).write_volatile(0x80),6=>write(0xE000E010,5),7=>write(0xE000E010,6),
        8=>write(0xE000E014,read(0xE000E014)-1),9=>write(0xE000E010,0),10=>write(0xE000E104,1<<8),_=>{}}}
    cortex_m::asm::dsb();cortex_m::asm::isb();let modified=snapshot();
    assert_eq!(error(prepared.check_commit()),case().error());assert_eq!(snapshot(),modified);
    unsafe {(*SNAPSHOTS.0.get())[1]=modified;}
    assert_eq!(headers(),unsafe {*HEADERS.0.get()});assert_eq!(frames(),unsafe {*FRAMES.0.get()});
    assert_eq!(STAGE.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire),Ok(0));
    log::fault_write_fmt(format_args!("STARTUP_NATIVE_ARMED variant={} actors=4 watchdog=false\r\n",VARIANT));
}
pub fn on_tick() {
    if VARIANT==1 && timer::systick::now()>=64 {
        cortex_m::interrupt::disable();
        let valid=STAGE.compare_exchange(1,3,Ordering::AcqRel,Ordering::Acquire).is_ok() && startup::completed();
        publish(valid,false);finish(valid);
    }
}
struct Text {bytes:[u8;96],used:usize}
impl fmt::Write for Text {
    fn write_str(&mut self,s:&str)->fmt::Result {
        let end=self.used.checked_add(s.len()).filter(|&n|n<=self.bytes.len()).ok_or(fmt::Error)?;
        self.bytes[self.used..end].copy_from_slice(s.as_bytes());self.used=end;Ok(())
    }
}
pub fn panic(info:&core::panic::PanicInfo<'_>)->! {
    cortex_m::interrupt::disable();
    if STAGE.compare_exchange(1,2,Ordering::AcqRel,Ordering::Acquire).is_err() {
        STARTUP_RESULT.status.store(3,Ordering::Release);loop {cortex_m::asm::nop();}
    }
    let location=info.location().is_some_and(|p|p.file().ends_with("cortex_m/startup.rs") || p.file().ends_with("cortex_m\\startup.rs"));
    let mut text=Text {bytes:[0;96],used:0};
    let message=fmt::write(&mut text,format_args!("{}",info.message())).is_ok() && text.bytes[..text.used]==*case().message().as_bytes();
    let valid=VARIANT!=1 && location && message;
    publish(valid,true);finish(valid)
}
fn finish(valid:bool)->! {
    log::fault_write_fmt(format_args!("STARTUP_NATIVE_RESULT {} reason={}\r\n",u32::from(!valid),case().error()));
    loop {cortex_m::asm::nop();}
}
fn publish(valid:bool,panic:bool) {
    let (ipsr,control,primask,faultmask,basepri)=registers();let trace=scheduler::trace_counters();
    let health=monitor::system_health();let mut ids=[usize::MAX;8];let count=scheduler::list_tasks(&mut ids);
    let header=[0x43585352,1,VARIANT,u32::from(!valid),u32::from(panic),case().error(),case().error(),u32::from(panic&&valid),
        ipsr,control,primask,faultmask,basepri,timer::systick::now(),scheduler::current_pid().unwrap_or(usize::MAX) as u32,
        count as u32,u32::from(monitor::watchdog_enabled()),WATCHDOG_REQUEST.load(Ordering::Relaxed),0,health.watchdog_feeds,
        1,4,trace.context_switches,trace.task_creates,u32::from(startup::completed()),cortex_m::register::msp::read(),
        cortex_m::register::psp::read(),read(0xE000ED28),read(0xE000ED2C),read(0xE000E010)&7,1,STAGE.load(Ordering::Acquire)];
    STARTUP_RESULT.status.store(1,Ordering::Release);
    let set=|i:usize,v:u32|STARTUP_RESULT.words[i].store(v,Ordering::Relaxed);
    for (i,v) in header.into_iter().enumerate() {set(i,v);}
    let after=snapshot();let after_headers=headers();let after_frames=frames();
    for (offset,data) in [(32,unsafe {(*SNAPSHOTS.0.get())[0]}),(64,unsafe {(*SNAPSHOTS.0.get())[1]}),(96,after)] {
        for (i,v) in data.into_iter().enumerate() {set(offset+i,v);}}
    for (offset,data) in [(128,unsafe {*HEADERS.0.get()}),(136,after_headers)] {
        for (i,v) in data.into_iter().enumerate() {set(offset+i,v);}}
    for (offset,data) in [(144,unsafe {*FRAMES.0.get()}),(216,after_frames)] {
        for (i,v) in data.into_iter().enumerate() {set(offset+i,v);}}
    STARTUP_RESULT.status.store(2,Ordering::Release);
}
