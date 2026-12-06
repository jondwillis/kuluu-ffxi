//
// Synthetic trial provider module (kuluu-next-f6s0.27.2.34). Not LSB behaviour.
//
//   Lets a client enter a zone whose area files are missing from the install. The lock server writes
//   synthetic/zone-map.cfg (scripts/synthetic_provider.py shim enable), one "<zone> <map>" pair per line.
//   When the map server queues s2c 0x00A (GP_SERV_COMMAND_LOGIN) with ZoneNo equal to <zone>, the module
//   changes only the ids that select data files:
//     MapNumber (u16 at 0x42) becomes <map>; the client picks the area model from it.
//     EventNo (u16 at 0x40) and EventNum (u16 at 0x62) become <map> when they equal <zone>.
//     MyroomMapNumber (u16 at 0xAA) becomes <map> only for a Mog House login (LoginState 1).
//   ZoneNo (u32 at 0x30) stays <zone>, so the client zone value is still <zone>. LSB keeps the zone,
//   its entities, weather and music. Without the file, or with no matching line, the module does nothing.
//
//   Built only into the derived image (scripts/synthetic_provider.py build-image).
//

#include "map/entities/char_entity.h"
#include "map/packets/basic.h"
#include "map/utils/moduleutils.h"

#include <cstddef>
#include <fstream>

namespace
{
constexpr uint16      LOGIN_OPCODE      = 0x00A;
constexpr std::size_t ZONE_NO           = 0x30;
constexpr std::size_t EVENT_NO          = 0x40;
constexpr std::size_t MAP_NUMBER        = 0x42;
constexpr std::size_t EVENT_NUM         = 0x62;
constexpr std::size_t LOGIN_STATE       = 0x80;
constexpr std::size_t MYROOM_MAP_NUMBER = 0xAA;
constexpr uint32      LOGIN_STATE_ROOM  = 1; // SAVE_LOGIN_STATE_MYROOM
} // namespace

class SyntheticZoneMapModule : public CPPModule
{
    void OnInit() override
    {
    }

    void OnPushPacket(CCharEntity* PChar, const std::unique_ptr<CBasicPacket>& packet) override
    {
        if (packet->getType() != LOGIN_OPCODE)
        {
            return;
        }

        const uint32  zone = packet->ref<uint32>(ZONE_NO);
        std::ifstream config("synthetic/zone-map.cfg");
        uint32        from = 0;
        uint32        to   = 0;
        while (config >> from >> to)
        {
            if (from != zone || to == 0 || to > 0xFFFF)
            {
                continue;
            }

            const auto map = static_cast<uint16>(to);
            packet->ref<uint16>(MAP_NUMBER) = map;
            if (packet->ref<uint16>(EVENT_NO) == zone)
            {
                packet->ref<uint16>(EVENT_NO) = map;
            }
            if (packet->ref<uint16>(EVENT_NUM) == zone)
            {
                packet->ref<uint16>(EVENT_NUM) = map;
            }
            if (packet->ref<uint32>(LOGIN_STATE) == LOGIN_STATE_ROOM)
            {
                packet->ref<uint16>(MYROOM_MAP_NUMBER) = map;
            }
            ShowInfo("[SYNTHETIC ZONE MAP] %s: 0x00A keeps ZoneNo %u, MapNumber now %u", PChar->getName().c_str(), zone, to);
            return;
        }
    }
};

REGISTER_CPP_MODULE(SyntheticZoneMapModule);
