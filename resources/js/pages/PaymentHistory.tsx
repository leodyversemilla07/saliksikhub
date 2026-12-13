import { Link } from '@inertiajs/react';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Entry = {
    id: number;
    title: string | null;
    journal_name: string | null;
    payer: string | null;
    payment_type: string;
    amount_minor: number;
    refunded_amount_minor: number | null;
    currency: string;
    status: string;
    payment_gateway: string | null;
    transaction_id: string | null;
    paid_at: string | null;
    created_at: string | null;
    refund_history: boolean;
};

export default function PaymentHistory({
    entries,
    journal,
    administrator,
    path,
    checkout,
    page,
    lastPage,
}: {
    entries: Entry[];
    journal: Journal | null;
    administrator: boolean;
    path: string;
    checkout: 'returned' | 'cancelled' | null;
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Payment history">
            <Link href={administrator ? '/admin' : '/dashboard'} className="text-sm underline">
                {administrator ? 'Journal administration' : 'Dashboard'}
            </Link>
            {!administrator && (
                <Link href="/my/subscriptions" className="ml-4 text-sm underline">
                    My subscriptions
                </Link>
            )}
            <h1 className="mb-8 mt-4 font-serif text-5xl">Payment history</h1>
            {checkout && (
                <p role="status" className="mb-6 rounded-md border p-4">
                    {checkout === 'returned'
                        ? 'This page shows the payment status once the payment provider confirms it. If it is still pending, check again shortly.'
                        : 'You left Checkout. Return to the manuscript or journal plan to resume a pending payment.'}
                </p>
            )}
            {entries.length === 0 ? (
                <p className="text-muted-foreground">No payments on this page.</p>
            ) : (
                <div className="overflow-x-auto rounded-md border">
                    <table className="w-full text-left text-sm">
                        <thead className="border-b bg-muted/50">
                            <tr>
                                <th className="p-3" scope="col">
                                    Payment
                                </th>
                                {administrator && (
                                    <th className="p-3" scope="col">
                                        Payer
                                    </th>
                                )}
                                <th className="p-3" scope="col">
                                    Amount
                                </th>
                                <th className="p-3" scope="col">
                                    Status
                                </th>
                                <th className="p-3" scope="col">
                                    Date (UTC)
                                </th>
                            </tr>
                        </thead>
                        <tbody className="divide-y">
                            {entries.map((entry) => (
                                <tr key={entry.id}>
                                    <td className="p-3">
                                        <span className="font-medium capitalize">
                                            {entry.payment_type.replaceAll('_', ' ')}
                                        </span>
                                        {entry.title && <span className="block">{entry.title}</span>}
                                        {entry.journal_name && (
                                            <span className="block text-muted-foreground">{entry.journal_name}</span>
                                        )}
                                        {entry.transaction_id && (
                                            <span className="block text-muted-foreground">{entry.transaction_id}</span>
                                        )}
                                        {entry.payment_gateway && (
                                            <span className="block text-muted-foreground">
                                                {entry.payment_gateway === 'paypal'
                                                    ? 'PayPal'
                                                    : entry.payment_gateway === 'stripe'
                                                      ? 'Stripe'
                                                      : entry.payment_gateway}
                                            </span>
                                        )}
                                        {administrator && entry.refund_history && (
                                            <Link
                                                href={`/admin/payments/${entry.id}/refunds`}
                                                className="mt-1 inline-block underline"
                                            >
                                                View refunds
                                            </Link>
                                        )}
                                    </td>
                                    {administrator && <td className="p-3">{entry.payer ?? '—'}</td>}
                                    <td className="whitespace-nowrap p-3">
                                        {entry.currency} {(entry.amount_minor / 100).toFixed(2)}
                                        {entry.refunded_amount_minor !== null && (
                                            <span className="block text-muted-foreground">
                                                Refunded {(entry.refunded_amount_minor / 100).toFixed(2)}
                                            </span>
                                        )}
                                    </td>
                                    <td className="p-3 capitalize">{entry.status.replaceAll('_', ' ')}</td>
                                    <td className="whitespace-nowrap p-3">
                                        {(entry.paid_at ?? entry.created_at)?.slice(0, 10) ?? '—'}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `${path}?page=${next}`} />
        </JournalLayout>
    );
}
