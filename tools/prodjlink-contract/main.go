// Command prodjlink-contract reads recorded Pro DJ Link sessions and prints
// L1NK's reading of each deck-state packet: the status packet's player, track,
// source, slot and play state, and the keep-alive's device number, kind, model
// and MAC. The output is the golden file the Rust port's differential test
// holds itself to.
//
// The deck-state parsers below are L1NK's, verbatim (DEADBA5E/L1NK at commit
// 857b76a): ParseStatus, PlayerStatus and its String from announce.go, and
// Kind, kindOf and the keep-alive field extraction from l1nk.go's
// Discovery.Read. Only the session-file reading around them is this tool's.
// When L1NK changes its reading, regenerate the golden files with this tool
// and the diff is what to port.
package main

import (
	"bufio"
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"os"
	"strconv"
	"strings"
)

// ---- L1NK, verbatim: announce.go ----

const (
	packetMagic   = "Qspt1WmJOL"
	typeStatusCDJ = 0x0a
)

type PlayerStatus struct {
	Play   byte
	Player byte
	Slot   byte
	Source byte
	Track  uint32
}

func ParseStatus(packet []byte) (PlayerStatus, bool) {
	if len(packet) < 0x80 || string(packet[:10]) != packetMagic || packet[10] != typeStatusCDJ {
		return PlayerStatus{}, false
	}
	return PlayerStatus{
		Play: packet[0x7b], Player: packet[0x21], Slot: packet[0x29], Source: packet[0x28],
		Track: binary.BigEndian.Uint32(packet[0x2c:]),
	}, true
}

func (s PlayerStatus) String() string {
	return fmt.Sprintf("player %d track %d from %d slot %d play %#x", s.Player, s.Track, s.Source, s.Slot, s.Play)
}

// ---- L1NK, verbatim: l1nk.go ----

type Kind byte

const (
	Unknown Kind = iota
	Player
	Mixer
	Computer
)

func (k Kind) String() string {
	switch k {
	case Player:
		return "player"
	case Mixer:
		return "mixer"
	case Computer:
		return "computer"
	}
	return "unknown"
}

func kindOf(deviceType, number byte) Kind {
	switch {
	case deviceType == 2 || deviceType == 3:
		return Mixer
	case deviceType == 4 || number >= 0x11 && number <= 0x1f:
		return Computer
	case deviceType == 1 && number >= 1 && number <= 6:
		return Player
	}
	return Unknown
}

// ---- this tool ----

// A session line's one datagram.
type packet struct {
	port uint16
	from string
	data []byte
}

// The prodjlink-session/1 line format: t= port= from= hex=.
func parseLine(line string) (packet, bool) {
	var out packet
	ok := false
	for _, field := range strings.Fields(line) {
		key, value, found := strings.Cut(field, "=")
		if !found {
			return packet{}, false
		}
		switch key {
		case "port":
			n, err := strconv.ParseUint(value, 10, 16)
			if err != nil {
				return packet{}, false
			}
			out.port = uint16(n)
		case "from":
			out.from = value
		case "hex":
			raw, err := hex.DecodeString(value)
			if err != nil {
				return packet{}, false
			}
			out.data = raw
			ok = true
		}
	}
	if out.from == "" || !ok {
		return packet{}, false
	}
	return out, true
}

func main() {
	if len(os.Args) < 2 {
		fmt.Fprintln(os.Stderr, "usage: prodjlink-contract SESSION...")
		os.Exit(2)
	}
	for _, path := range os.Args[1:] {
		f, err := os.Open(path)
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
		scanner := bufio.NewScanner(f)
		for scanner.Scan() {
			line := scanner.Text()
			if line == "" || strings.HasPrefix(line, "#") {
				continue
			}
			pkt, ok := parseLine(line)
			if !ok {
				continue
			}
			if len(pkt.data) <= 10 || string(pkt.data[:10]) != packetMagic {
				continue
			}
			typ := pkt.data[10]
			if pkt.port == 50002 && typ == typeStatusCDJ {
				if st, ok := ParseStatus(pkt.data); ok {
					fmt.Printf("status %s\n", st)
				}
				continue
			}
			// The keep-alive on the announce port, as Discovery.Read folds it
			// into a Device (l1nk.go): number at 0x24, type at 0x34, MAC at
			// 0x26..0x2c, model name at 0x0c..0x20.
			if pkt.port == 50000 && typ == 6 && len(pkt.data) >= 54 {
				number := pkt.data[0x24]
				deviceType := pkt.data[0x34]
				mac := pkt.data[0x26:0x2c]
				model := strings.TrimSpace(string([]byte(strings.TrimRight(string(pkt.data[0x0c:0x20]), "\x00"))))
				fmt.Printf("device %d %s %s %x\n", number, kindOf(deviceType, number), model, mac)
			}
		}
		if err := scanner.Err(); err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
	}
}
