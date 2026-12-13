import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout from '@/layouts/JournalLayout';

type Refund = {
    id: number;
    amount_minor: number;
    status: string;
    reason: string | null;
    created_at: string | null;
};

function inProgress(refund: Refund) {
    return ['requesting', 'pending', 'requires_action'].includes(refund.status);
}

function statusLabel(status: string, provider: string) {
    switch (status) {
        case 'requesting':
            return `Awaiting ${provider} confirmation`;
        case 'requires_action':
            return `Action required in ${provider}`;
        case 'not_found':
            return `No refund found in ${provider}`;
        default:
            return status.replaceAll('_', ' ');
    }
}

function money(amount: number, currency: string) {
    return `${currency} ${(amount / 100).toFixed(2)}`;
}

export default function PaymentRefunds({
    payment,
    refunds,
    paymentsPath,
    enabled,
    subscription,
}: {
    payment: {
        id: number;
        currency: string;
        amount_minor: number;
        refunded_minor: number;
        reference: string | null;
        provider: string;
    };
    refunds: Refund[];
    paymentsPath: string;
    enabled: boolean;
    subscription: boolean;
}) {
    const path = `/admin/payments/${payment.id}/refunds`;
    const remaining = payment.amount_minor - payment.refunded_minor;
    const pending = refunds.some(inProgress);

    return (
        <JournalLayout journal={null} title="Payment refunds">
            <Link href={paymentsPath} className="text-sm underline">
                Payment history
            </Link>
            <h1 className="mb-6 mt-4 font-serif text-5xl">Payment refunds</h1>
            {payment.reference && <p className="mb-4 text-sm text-muted-foreground">{payment.reference}</p>}
            <dl className="mb-8 flex flex-wrap gap-6 text-sm">
                {[
                    ['Original payment', payment.amount_minor],
                    ['Confirmed refunds', payment.refunded_minor],
                    ['Remaining balance', remaining],
                ].map(([label, amount]) => (
                    <div key={label}>
                        <dt className="text-muted-foreground">{label}</dt>
                        <dd className="font-semibold">{money(Number(amount), payment.currency)}</dd>
                    </div>
                ))}
            </dl>

            <div className="grid max-w-3xl gap-6">
                {enabled && remaining > 0 && !pending && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Issue a {payment.provider} refund</CardTitle>
                        </CardHeader>
                        <CardContent>
                            {subscription && (
                                <p className="mb-4 text-sm">
                                    Refunding the full payment ends the subscription term it purchased.
                                </p>
                            )}
                            <Form
                                action={path}
                                method="post"
                                errorBag="newRefund"
                                className="grid gap-4"
                                onBefore={() => window.confirm('Send this refund to the original payment method?')}
                            >
                                {({ errors, processing }) => (
                                    <>
                                        <input
                                            type="hidden"
                                            name="expected_refunded_minor"
                                            value={payment.refunded_minor}
                                        />
                                        <AccountField
                                            name="amount"
                                            label={`Refund amount (${payment.currency})`}
                                            type="number"
                                            min="0.01"
                                            max={(remaining / 100).toFixed(2)}
                                            step="0.01"
                                            defaultValue={(remaining / 100).toFixed(2)}
                                            required
                                            error={errors.amount}
                                        />
                                        <label className="grid gap-2 text-sm">
                                            Reason
                                            <select name="reason" className="rounded-md border bg-background px-3 py-2">
                                                <option value="requested_by_customer">Requested by customer</option>
                                                <option value="duplicate">Duplicate payment</option>
                                            </select>
                                            {errors.reason && (
                                                <span role="alert" className="text-destructive">
                                                    {errors.reason}
                                                </span>
                                            )}
                                        </label>
                                        <Button type="submit" className="justify-self-start" disabled={processing}>
                                            Issue refund
                                        </Button>
                                    </>
                                )}
                            </Form>
                        </CardContent>
                    </Card>
                )}
                {!enabled && remaining > 0 && (
                    <p className="text-sm text-muted-foreground">
                        {payment.provider} refunds are currently unavailable.
                    </p>
                )}
                {refunds.length > 0 && (
                    <section aria-labelledby="refund-history" className="grid gap-3">
                        <h2 id="refund-history" className="font-serif text-3xl">
                            Refund history
                        </h2>
                        <ul className="divide-y rounded-md border">
                            {refunds.map((refund) => (
                                <li key={refund.id} className="grid gap-3 p-4 text-sm">
                                    <div className="flex flex-wrap items-center gap-3">
                                        <span className="font-semibold">
                                            {money(refund.amount_minor, payment.currency)}
                                        </span>
                                        <Badge variant="outline" className="capitalize">
                                            {statusLabel(refund.status, payment.provider)}
                                        </Badge>
                                        {refund.created_at && (
                                            <span className="text-muted-foreground">
                                                {refund.created_at.slice(0, 10)} (UTC)
                                            </span>
                                        )}
                                    </div>
                                    {refund.reason && (
                                        <p className="capitalize text-muted-foreground">
                                            {refund.reason.replaceAll('_', ' ')}
                                        </p>
                                    )}
                                    {enabled && inProgress(refund) && (
                                        <Form action={path} method="post" errorBag={`refund-${refund.id}`}>
                                            {({ errors, processing }) => (
                                                <>
                                                    <input type="hidden" name="resume" value={refund.id} />
                                                    <Button
                                                        variant="outline"
                                                        size="sm"
                                                        type="submit"
                                                        disabled={processing}
                                                    >
                                                        {refund.status === 'requesting'
                                                            ? 'Retry refund'
                                                            : `Check ${payment.provider} status`}
                                                    </Button>
                                                    {errors.amount && (
                                                        <p className="mt-2 text-destructive" role="alert">
                                                            {errors.amount}
                                                        </p>
                                                    )}
                                                </>
                                            )}
                                        </Form>
                                    )}
                                </li>
                            ))}
                        </ul>
                    </section>
                )}
            </div>
        </JournalLayout>
    );
}
