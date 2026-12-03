//
// Synthetic trial provider module (kuluu-next-dwfc.2.7). Not LSB behaviour.
//
//   Gives the server's own fight-start packet (s2c 0x115) known values. LSB rolls the fight values
//   (CalculateStamina takes a 95..105 percent roll; the intuition adds a moon roll), and no Lua or
//   database setting fixes them. The lock server writes synthetic/fish-fight.cfg with one packet file
//   name, a file that `!inject` accepts (scripts/synthetic_provider.py shim enable). While that file
//   names a 24-byte 0x115, every 0x115 that the map server queues for a character takes the 20 body
//   bytes of the fixture. The header and sequence stay. The server keeps its hook, timing and catch.
//
//   The module also writes the fixture values into the hooked-fish record. The end of the fight
//   (c2s 0x110 mode 3) compares the intuition that the client returns with that record, so the catch
//   stays valid. Without the file, or with an empty one, the module does nothing.
//
//   Built only into the derived image (scripts/synthetic_provider.py build-image).
//

#include "map/entities/char_entity.h"
#include "map/packets/basic.h"
#include "map/utils/fishingutils.h"
#include "map/utils/moduleutils.h"

#include <cstdio>
#include <cstring>
#include <fstream>
#include <string>

namespace
{
constexpr uint16      FISH_OPCODE = 0x115;
constexpr std::size_t FISH_SIZE   = 24;
constexpr std::size_t BODY        = 4;

// Reads a file written for `!inject`: the size comes from header byte 1, as in CLuaBaseEntity::injectPacket.
auto readFight(const std::string& name, uint8 (&out)[FISH_SIZE]) -> bool
{
    FILE* file = fopen(("synthetic/" + name).c_str(), "rb");
    if (!file)
    {
        ShowError("[SYNTHETIC FISH FIGHT] cannot open %s", name.c_str());
        return false;
    }

    uint8 size = 0;
    fseek(file, 1, SEEK_SET);
    const bool ok = fread(&size, 1, 1, file) == 1 && (size & ~1) * 2U == FISH_SIZE && fseek(file, 0, SEEK_SET) == 0 &&
                    fread(out, 1, FISH_SIZE, file) == FISH_SIZE;
    fclose(file);
    if (!ok || ((out[0] | (out[1] & 1) << 8) != FISH_OPCODE))
    {
        ShowError("[SYNTHETIC FISH FIGHT] %s is not a 24-byte 0x115 packet file", name.c_str());
        return false;
    }
    return true;
}

template <typename T>
auto field(const uint8 (&packet)[FISH_SIZE], std::size_t offset) -> T
{
    T value{};
    std::memcpy(&value, packet + BODY + offset, sizeof(T));
    return value;
}
} // namespace

class SyntheticFishFightModule : public CPPModule
{
    void OnInit() override
    {
    }

    void OnPushPacket(CCharEntity* PChar, const std::unique_ptr<CBasicPacket>& packet) override
    {
        if (packet->getType() != FISH_OPCODE)
        {
            return;
        }

        std::ifstream config("synthetic/fish-fight.cfg");
        std::string   name;
        if (!(config >> name))
        {
            return; // stock LSB values
        }

        uint8 fixture[FISH_SIZE];
        if (!readFight(name, fixture))
        {
            return;
        }

        std::memcpy(&packet->ref<uint8>(BODY), fixture + BODY, FISH_SIZE - BODY);

        // Body layout of GP_SERV_COMMAND_FISH (packets/s2c/0x115_fish.h).
        if (fishresponse_t* fish = PChar->hookedFish)
        {
            fish->stamina   = field<uint16>(fixture, 0);
            fish->delay     = field<uint16>(fixture, 2);
            fish->regen     = field<uint16>(fixture, 4);
            fish->response  = field<uint16>(fixture, 6);
            fish->attackdmg = field<uint16>(fixture, 8);
            fish->heal      = field<uint16>(fixture, 10);
            fish->timelimit = field<uint16>(fixture, 12);
            fish->hooksense = field<uint8>(fixture, 14);
            fish->special   = field<uint32>(fixture, 16);
        }
        ShowInfo("[SYNTHETIC FISH FIGHT] %s: 0x115 from %s", PChar->getName().c_str(), name.c_str());
    }
};

REGISTER_CPP_MODULE(SyntheticFishFightModule);
