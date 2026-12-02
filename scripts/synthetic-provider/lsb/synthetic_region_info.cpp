//
// Synthetic trial provider module (kuluu-next-f6s0.27.65). Not LSB behaviour.
//
//   Answers c2s 0x05A (Region Info request) with fixture packets instead of the LSB defaults.
//   The lock server writes synthetic/region-info.cfg, one packet file name per line, each a file
//   that `!inject` accepts (scripts/synthetic_provider.py shim enable). While the file lists a
//   0x05E packet or a 0x071 Mode 3 packet, that packet replaces the LSB one; the other stays stock.
//   Without the file, or with an empty one, the module does nothing and LSB answers as usual.
//
//   Built only into the derived image (scripts/synthetic_provider.py build-image).
//

#include "map/entities/char_entity.h"
#include "map/map_session.h"
#include "map/packets/basic.h"
#include "map/packets/s2c/0x05e_conquest.h"
#include "map/packets/s2c/0x071_influence_colonization.h"
#include "map/utils/moduleutils.h"

#include <cstdio>
#include <fstream>
#include <memory>
#include <string>
#include <vector>

namespace
{
constexpr uint16 REQUEST_OPCODE = 0x05A;
constexpr uint16 CONQUEST_OPCODE = 0x05E;
constexpr uint16 INFLUENCE_OPCODE = 0x071;
constexpr uint8  COLONIZATION_MODE = 3;

// Reads a file written for `!inject`: the size comes from header byte 1, as in CLuaBaseEntity::injectPacket.
auto readPacket(const std::string& name) -> std::unique_ptr<CBasicPacket>
{
    FILE* file = fopen(("synthetic/" + name).c_str(), "rb");
    if (!file)
    {
        ShowError("[SYNTHETIC REGION INFO] cannot open %s", name.c_str());
        return nullptr;
    }

    auto  packet = std::make_unique<CBasicPacket>();
    uint8 size   = 0;
    fseek(file, 1, SEEK_SET);
    const bool ok = fread(&size, 1, 1, file) == 1 && size * 2U <= PACKET_SIZE && (fseek(file, 0, SEEK_SET) == 0) &&
                    fread(static_cast<uint8*>(*packet), 1, size * 2U, file) == size * 2U;
    fclose(file);
    if (!ok)
    {
        ShowError("[SYNTHETIC REGION INFO] bad packet file %s", name.c_str());
        return nullptr;
    }
    return packet;
}
} // namespace

class SyntheticRegionInfoModule : public CPPModule
{
    void OnInit() override
    {
    }

    auto OnIncomingPacket(MapSession* PSession, CCharEntity* PChar, CBasicPacket& packet) -> bool override
    {
        if (packet.getType() != REQUEST_OPCODE)
        {
            return false;
        }

        std::ifstream      config("synthetic/region-info.cfg");
        std::string        line;
        std::unique_ptr<CBasicPacket> conquest;
        std::unique_ptr<CBasicPacket> colonization;
        while (std::getline(config, line))
        {
            if (line.empty())
            {
                continue;
            }
            auto fixture = readPacket(line);
            if (!fixture)
            {
                continue;
            }
            const uint16 opcode = fixture->getType();
            if (opcode == CONQUEST_OPCODE)
            {
                conquest = std::move(fixture);
            }
            else if (opcode == INFLUENCE_OPCODE && static_cast<uint8*>(*fixture)[4] == COLONIZATION_MODE)
            {
                colonization = std::move(fixture);
            }
        }

        if (!conquest && !colonization)
        {
            return false; // stock LSB reply
        }

        // Same order as LSB (0x05a_reqconquest.cpp). A fixture replaces its stock packet.
        if (conquest)
        {
            PChar->pushPacket(std::move(conquest));
        }
        else
        {
            PChar->pushPacket<GP_SERV_COMMAND_CONQUEST>(PChar);
        }

        if (colonization)
        {
            PChar->pushPacket(std::move(colonization));
        }
        else
        {
            PChar->pushPacket<GP_SERV_COMMAND_INFLUENCE::COLONIZATION>(PChar);
        }
        return true;
    }
};

REGISTER_CPP_MODULE(SyntheticRegionInfoModule);
