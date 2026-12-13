import { Form, Link } from '@inertiajs/react';
import CheckoutGateway from '@/components/CheckoutGateway';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

type Offer = {
    id: number;
    name: string;
    description: string | null;
    cost_minor: number;
    currency: string;
    duration_months: number;
};

type Pending = {
    plan_id: number;
    name: string;
    amount_minor: number;
    currency: string;
    duration_months: number;
    gateway: string;
    save_card: boolean;
};

function CheckoutForm({
    journal,
    plan,
    amount,
    currency,
    months,
    accessThrough,
    label,
    gateways,
    automaticBilling = false,
    savedConsent,
}: {
    journal: number;
    plan: number;
    amount: number;
    currency: string;
    months: number;
    accessThrough: string | null;
    label: string;
    gateways: string[];
    automaticBilling?: boolean;
    savedConsent?: boolean;
}) {
    return (
        <Form
            action={`/journals/${journal}/subscriptions/${plan}/checkout`}
            method="post"
            errorBag={`checkout-${plan}`}
        >
            {({ errors, processing }) => (
                <>
                    <input type="hidden" name="amount_minor" value={amount} />
                    <input type="hidden" name="currency" value={currency} />
                    <input type="hidden" name="duration_months" value={months} />
                    <input type="hidden" name="access_through" value={accessThrough ?? ''} />
                    <CheckoutGateway gateways={gateways} error={errors.gateway} />
                    {savedConsent !== undefined ? (
                        <>
                            <input type="hidden" name="save_card" value={String(savedConsent)} />
                            {savedConsent && <p className="text-sm">This checkout includes automatic renewal.</p>}
                        </>
                    ) : automaticBilling ? (
                        <label className="my-3 flex items-start gap-2 text-sm">
                            <input className="mt-1" type="checkbox" name="save_card" value="true" />
                            <span>
                                Automatically renew with Stripe for {currency} {(amount / 100).toFixed(2)} every{' '}
                                {months === 1 ? 'month' : `${months} months`}. Your card is charged on the last day of
                                each term. You can turn this off in My subscriptions.
                            </span>
                        </label>
                    ) : null}
                    <Button type="submit" disabled={processing || gateways.length === 0}>
                        {label}
                    </Button>
                    {errors.amount_minor && (
                        <p className="mt-2 text-sm text-destructive" role="alert">
                            {errors.amount_minor}
                        </p>
                    )}
                    {errors.save_card && (
                        <p className="mt-2 text-sm text-destructive" role="alert">
                            {errors.save_card}
                        </p>
                    )}
                </>
            )}
        </Form>
    );
}

function Price({ amount, currency, months }: { amount: number; currency: string; months: number }) {
    return (
        <p className="text-sm">
            <span className="text-lg font-semibold">
                {currency} {(amount / 100).toFixed(2)}
            </span>
            <span className="text-muted-foreground">
                {' '}
                for {months} {months === 1 ? 'month' : 'months'}
            </span>
        </p>
    );
}

export default function JournalSubscriptions({
    journal,
    offers,
    pending,
    accessThrough,
    accountState,
    gateways,
    automaticBilling,
}: {
    journal: Journal;
    offers: Offer[];
    pending: Pending | null;
    accessThrough: string | null;
    accountState: 'guest' | 'unverified' | 'verified';
    gateways: string[];
    automaticBilling: boolean;
}) {
    return (
        <JournalLayout journal={journal} title="Journal subscriptions">
            <div className="mb-8 flex flex-wrap items-end justify-between gap-3">
                <div>
                    <p className="text-sm text-muted-foreground">{journal.name}</p>
                    <h1 className="mt-1 font-serif text-5xl">Journal subscriptions</h1>
                </div>
                {accountState === 'verified' && (
                    <Link href="/my/subscriptions" className="text-sm underline">
                        My subscriptions
                    </Link>
                )}
            </div>
            {accessThrough && (
                <p className="mb-6 text-sm">
                    Your latest term ends {accessThrough} (UTC). A renewal starts the following day.
                </p>
            )}
            {pending ? (
                <Card className="max-w-md">
                    <CardHeader>
                        <CardTitle>Checkout in progress</CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-3">
                        <p className="font-medium">{pending.name}</p>
                        <Price
                            amount={pending.amount_minor}
                            currency={pending.currency}
                            months={pending.duration_months}
                        />
                        <CheckoutForm
                            journal={journal.id}
                            plan={pending.plan_id}
                            amount={pending.amount_minor}
                            currency={pending.currency}
                            months={pending.duration_months}
                            accessThrough={accessThrough}
                            label="Resume checkout"
                            gateways={gateways.filter((gateway) => gateway === pending.gateway)}
                            savedConsent={pending.save_card}
                        />
                    </CardContent>
                </Card>
            ) : offers.length > 0 ? (
                <>
                    {(accountState === 'guest' || accountState === 'unverified') && (
                        <p className="mb-6 text-sm">
                            <Link href={accountState === 'guest' ? '/login' : '/verify-email'} className="underline">
                                {accountState === 'guest' ? 'Sign in' : 'Verify your email'}
                            </Link>{' '}
                            to subscribe.
                        </p>
                    )}
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                        {offers.map((offer) => (
                            <Card key={offer.id}>
                                <CardHeader>
                                    <CardTitle>{offer.name}</CardTitle>
                                </CardHeader>
                                <CardContent className="grid gap-4">
                                    {offer.description && (
                                        <p className="whitespace-pre-wrap text-sm text-muted-foreground">
                                            {offer.description}
                                        </p>
                                    )}
                                    <Price
                                        amount={offer.cost_minor}
                                        currency={offer.currency}
                                        months={offer.duration_months}
                                    />
                                    {accountState === 'verified' && (
                                        <CheckoutForm
                                            journal={journal.id}
                                            plan={offer.id}
                                            amount={offer.cost_minor}
                                            currency={offer.currency}
                                            months={offer.duration_months}
                                            accessThrough={accessThrough}
                                            gateways={gateways}
                                            automaticBilling={automaticBilling}
                                            label={accessThrough ? 'Continue to renewal' : 'Continue to checkout'}
                                        />
                                    )}
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                </>
            ) : (
                <p className="text-muted-foreground">This journal has no online plans available for purchase.</p>
            )}
        </JournalLayout>
    );
}
