#pragma once

#include "CoreMinimal.h"
#include "GameFramework/DefaultPawn.h"
#include "DfFlyPawn.generated.h"

/** Free-fly camera used while the first-person tower/walking controller is not ported yet. WASD + mouse, E/Q (or Space/Ctrl) up and down, mouse wheel = speed. */
UCLASS()
class DASFLUGLOTSEN_API ADfFlyPawn : public ADefaultPawn
{
	GENERATED_BODY()
public:
	ADfFlyPawn();
	virtual void BeginPlay() override;
	virtual void SetupPlayerInputComponent(UInputComponent* PlayerInputComponent) override;

private:
	void SpeedUp();
	void SpeedDown();
	float SpeedMetersPerSecond = 40.f;
	void ApplySpeed();
};
