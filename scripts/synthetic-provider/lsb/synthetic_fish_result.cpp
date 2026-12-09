//
// Synthetic trial provider module. Not LSB behaviour.
//
//   Forces the outcome roll of a won fishing fight. When the client ends the fight with the catch at
//   stamina 4 or less (c2s 0x110 mode 3), ReelCheck rolls the hooked record's lose, line-snap and
//   rod-break chances in that order. CalculateFishSense caps each at 55 percent, and a ranking high
//   enough for a rod break also enables a line snap, so no database row makes a rod break certain.
//
//   While synthetic/fish-result.cfg holds the word `rodbreak`, the module sets those chances to 0, 0
//   and 100 when the map server queues the fight start (s2c 0x115) for a character. RodBreak, LoseCatch
//   and the result status, message and item change then come from LSB's own code. The packet is already
//   built, so its fight values and sense keep the stock roll. A lost fight, a release or a timeout still
//   ends without a rod break. Without the file, or with another word, the module does nothing.
//
//   Built only into the derived image (scripts/synthetic_provider.py build-image).
//

#include "map/entities/char_entity.h"
#include "map/packets/basic.h"
#include "map/utils/fishingutils.h"
#include "map/utils/moduleutils.h"

#include <fstream>
#include <string>

namespace
{
constexpr uint16 FISH_OPCODE = 0x115;
// ReelCheck compares GetRandomNumber(100), which is 0..99, with each chance.
constexpr uint8 ALWAYS = 100;
} // namespace

class SyntheticFishResultModule : public CPPModule
{
    void OnInit() override
    {
    }

    void OnPushPacket(CCharEntity* PChar, const std::unique_ptr<CBasicPacket>& packet) override
    {
        if (packet->getType() != FISH_OPCODE || PChar->hookedFish == nullptr)
        {
            return;
        }

        std::ifstream config("synthetic/fish-result.cfg");
        std::string   word;
        if (!(config >> word) || word != "rodbreak")
        {
            return; // stock LSB roll
        }

        fishresponse_t* fish    = PChar->hookedFish;
        fish->lose.chance       = 0;
        fish->lsnap.chance      = 0;
        fish->rbreak.failReason = FISHINGFAILTYPE_RODBREAK;
        fish->rbreak.chance     = ALWAYS;
        ShowInfo("[SYNTHETIC FISH RESULT] %s: next won fight ends in a rod break", PChar->getName().c_str());
    }
};

REGISTER_CPP_MODULE(SyntheticFishResultModule);
