//! Czyj jest port na tym komputerze. Pod znanym numerem może słuchać każdy program, więc przed rozmową
//! sprawdzamy, kto naprawdę odpowiada.

use crate::program;
use std::{ffi::c_void, net::Ipv4Addr};
use windows::Win32::{
    Foundation::NO_ERROR,
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCP_STATE_ESTAB, MIB_TCP_STATE_LISTEN, TCP_TABLE_OWNER_PID_ALL,
    },
};

/// `AF_INET`: tylko IPv4.
const IPV4: u32 = 2;
/// Tablica może urosnąć między pytaniem o rozmiar a odczytem.
const TRIES: usize = 4;

/// Pliki exe programów, które czekają na połączenia pod 127.0.0.1 na tym porcie. Pusty napis, gdy Windows
/// nie pozwala sprawdzić, czyj to proces.
pub fn listening(port: u16) -> Vec<String> {
    let near = |row: &&MIB_TCPROW_OWNER_PID| [Ipv4Addr::LOCALHOST, Ipv4Addr::UNSPECIFIED].contains(&address(row.dwLocalAddr));
    let list = rows();
    let found = list.iter().filter(|row| row.dwState == MIB_TCP_STATE_LISTEN.0 as u32 && number(row.dwLocalPort) == port).filter(near);
    found.map(|row| program::exe(row.dwOwningPid).unwrap_or_default()).collect()
}

/// Plik exe programu po drugiej stronie połączenia z `ours` do `port`, oba pod 127.0.0.1. Puste, gdy jeszcze
/// nie wiadomo.
pub fn answering(port: u16, ours: u16) -> Option<String> {
    let list = rows();
    let row = list.iter().find(|row| {
        row.dwState == MIB_TCP_STATE_ESTAB.0 as u32
            && (address(row.dwLocalAddr), number(row.dwLocalPort)) == (Ipv4Addr::LOCALHOST, port)
            && (address(row.dwRemoteAddr), number(row.dwRemotePort)) == (Ipv4Addr::LOCALHOST, ours)
    })?;
    program::exe(row.dwOwningPid)
}

fn address(raw: u32) -> Ipv4Addr {
    Ipv4Addr::from(raw.to_ne_bytes())
}

/// Numer portu leży w dwóch pierwszych bajtach, w kolejności sieciowej.
fn number(raw: u32) -> u16 {
    let [high, low, ..] = raw.to_ne_bytes();
    u16::from_be_bytes([high, low])
}

fn rows() -> Vec<MIB_TCPROW_OWNER_PID> {
    let mut size = 0;
    unsafe { GetExtendedTcpTable(None, &mut size, false, IPV4, TCP_TABLE_OWNER_PID_ALL, 0) };
    for _ in 0..TRIES {
        size += 4096; // zapas na połączenia, które właśnie powstają
        let mut table = vec![0u32; (size as usize).div_ceil(size_of::<u32>())];
        let start = table.as_mut_ptr().cast::<c_void>();
        if unsafe { GetExtendedTcpTable(Some(start), &mut size, false, IPV4, TCP_TABLE_OWNER_PID_ALL, 0) } != NO_ERROR.0 {
            continue;
        }
        // Najpierw liczba wierszy, a zaraz za nią same wiersze: po sześć liczb każdy.
        const WIDTH: usize = size_of::<MIB_TCPROW_OWNER_PID>() / size_of::<u32>();
        let (count, rest) = (table[0] as usize, &table[1..]);
        let row = |part: &[u32; WIDTH]| MIB_TCPROW_OWNER_PID {
            dwState: part[0],
            dwLocalAddr: part[1],
            dwLocalPort: part[2],
            dwRemoteAddr: part[3],
            dwRemotePort: part[4],
            dwOwningPid: part[5],
        };
        return rest.as_chunks().0.iter().take(count).map(row).collect();
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn a_port_leads_to_its_program() {
        let own = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let names = |list: Vec<String>| list.iter().map(|exe| exe.to_lowercase()).collect::<Vec<_>>();
        assert_eq!(names(listening(port)), std::slice::from_ref(&own));

        let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let ours = client.local_addr().unwrap().port();
        let _server = listener.accept().unwrap();
        assert_eq!(answering(port, ours).unwrap().to_lowercase(), own);
        assert_eq!(answering(port, ours.wrapping_add(1)), None, "cudze połączenie");

        drop(listener);
        assert!(listening(port).is_empty());
    }

    #[test]
    fn numbers_are_read_in_network_order() {
        assert_eq!(number(u32::from_ne_bytes([0x67, 0xac, 0, 0])), 26540);
        assert_eq!(address(u32::from_ne_bytes([127, 0, 0, 1])), Ipv4Addr::LOCALHOST);
    }
}
